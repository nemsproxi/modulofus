<script lang="ts">
  import { open, save } from '@tauri-apps/plugin-dialog'
  import { untrack } from 'svelte'
  import BackgroundSettings from './BackgroundSettings.svelte'
  import Icon from './Icon.svelte'
  import { SEND } from './CopyName.svelte'
  import Switch from './Switch.svelte'
  import { themes } from './themes'
  import UpdateNotice from './UpdateNotice.svelte'
  import { backend, inTauri, sameAction, triggerName, type Action, type AppState, type ClickMethod, type Trigger } from '../api'

  /** `aim` : endroit à montrer d'emblée, en arrière-plan ou en bas. */
  let { state: app, aim = '' }: { state: AppState; aim?: string } = $props()
  const here = (at: string) => (node: HTMLElement) => { if (untrack(() => aim) !== at) return; node.focus(); node.scrollIntoView?.({ block: 'center' }) }
  let waiting = $state('')
  let error = $state<{ name: string; text: string } | null>(null)
  let note = $state('')

  /** Comptes ouverts, puis ceux qui ont un raccourci sans être ouverts. */
  let names = $derived([...new Set([
    ...app.accounts.flatMap((a) => a.name ?? []),
    ...app.settings.bindings.flatMap(([, a]) => (typeof a === 'object' ? a.account : [])),
  ])])
  let active = $derived(app.settings.panels.windows.enabled)
  let rows = $derived<{ name: string; action: Action }[]>([
    { name: 'Recherche globale', action: 'search' },
    { name: 'Fenêtre suivante', action: 'next' },
    { name: 'Fenêtre précédente', action: 'previous' },
    { name: 'Premier personnage', action: 'first' },
    { name: 'Revenir au précédent affiché', action: 'back' },
    { name: "Fenêtre qui m'appelle", action: 'nextAlert' },
    { name: 'Couper le même clic', action: 'stopRepeat' },
    ...names.map((account) => ({ name: account, action: { account } as Action })),
  ])
  const methods: { id: ClickMethod; name: string; tag: string; help: string }[] = [
    { id: 'foreground', name: 'Fenêtre par fenêtre', tag: 'conseillé', help: 'Chaque fenêtre passe devant un court instant' },
    { id: 'background', name: 'En arrière-plan', tag: 'souvent ignoré', help: "Rapide, mais Dofus 3 l'ignore souvent" },
  ]
  const current = (action: Action) => app.settings.bindings.find(([, a]) => sameAction(a, action))?.[0]

  /** La recherche reste visible même sans raccourci : elle sert partout. */
  const shown = (r: { action: Action }) => r.action === 'search' || !!current(r.action)
  let folded = $derived(rows.filter((r) => !shown(r)))

  async function change(name: string, action: Action) {
    if (waiting) return
    waiting = name
    error = null
    try {
      const trigger = await backend.invoke<Trigger | null>('capture_trigger')
      if (trigger) await backend.invoke('set_binding', { action, trigger })
    } catch (e) {
      error = { name, text: String(e) }
    } finally {
      waiting = ''
    }
  }
  const remove = (action: Action) => backend.invoke('set_binding', { action, trigger: null })

  const filters = [{ name: 'Réglages ModuloFus', extensions: ['json'] }]
  async function files(run: () => Promise<string>) {
    try { note = await run() } catch (e) { note = String(e) }
  }
  const exporter = () => files(async () => {
    const path = inTauri ? await save({ filters, defaultPath: 'modulofus-reglages.json' }) : null
    if (!path) return ''
    await backend.invoke('export_settings', { path })
    return 'Réglages exportés.'
  })
  const importer = () => files(async () => {
    const path = inTauri ? await open({ filters }) : null
    if (!path) return ''
    await backend.invoke('import_settings', { path })
    return 'Réglages importés. Les précédents sont gardés dans avant-import.json, à côté des données de ModuloFus.'
  })
  const diagnostic = () => files(async () => {
    await navigator.clipboard.writeText(await backend.invoke<string>('diagnostic'))
    return `Copié. ${SEND}. Aucun nom de personnage dedans.`
  })
</script>

<h2>En arrière-plan</h2>
<BackgroundSettings state={app} {aim} />

<h2>Raccourcis</h2>
{#snippet shortcut(name: string, action: Action)}
  {let trigger = $derived(current(action))}
  <div class="row">
    <span class="grow">{name}</span>
    {#if waiting === name}
      <span class="mut">Appuie sur une touche</span>
    {:else}
      <button class={['key', { none: !trigger }]} disabled={!active && action !== 'search'} aria-label={`${name} : ${trigger ? triggerName(trigger) : 'aucun'}`} onclick={() => change(name, action)}>
        {trigger ? triggerName(trigger) : 'Choisir'}
      </button>
      {#if trigger}<button class="x" aria-label={`Retirer : ${name}`} title="Retirer" onclick={() => remove(action)}><Icon name="close" /></button>{/if}
    {/if}
  </div>
  {#if error?.name === name}<p class="warn">{error.text}</p>{/if}
{/snippet}
{#each rows.filter(shown) as r (r.name)}{@render shortcut(r.name, r.action)}{/each}
{#if folded.length}
  <details><summary>Ajouter un raccourci <span class="mut">{folded.length}</span></summary>
    {#each folded as r (r.name)}{@render shortcut(r.name, r.action)}{/each}
  </details>
{/if}
{#if !active}<p class="mut">Active « Fenêtres & souris » pour les changer</p>{/if}

<h2>Même clic partout</h2>
{#each methods as m (m.id)}
  <label class="row" title={m.help}>
    <input type="radio" name="method" checked={app.settings.click_method === m.id}
      onchange={() => backend.invoke('set_click_method', { method: m.id })} />
    <span class="grow">{m.name}</span><span class="mut">{m.tag}</span>
  </label>
{/each}

<h2>ModuloFus</h2>
<label class="row"><span class="grow">Thème</span>
  <select aria-label="Thème" value={app.settings.theme} onchange={(e) => backend.invoke('set_theme', { theme: e.currentTarget.value })}>
    {#each themes as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
  </select></label>
<div class="row" title="Au lancement ou à la fermeture, jamais pendant que tu joues"><span class="grow">Mises à jour automatiques</span>
  <Switch label="Mises à jour automatiques" on={app.settings.auto_update} change={(on) => backend.invoke('set_auto_update', { on })} /></div>
<div class="row"><span class="grow">Version {app.version}{app.update.status === 'upToDate' ? ', à jour' : ''}</span>
  <button class="btn" {@attach here('update')} disabled={app.update.status === 'checking'} onclick={() => backend.invoke('update_check')}>Vérifier</button></div>
<UpdateNotice state={app} full />
<div class="even">
  <button class="btn" title="Enregistrer tes réglages dans un fichier" onclick={exporter}>Exporter</button>
  <button class="btn" title="Reprendre les réglages d'un fichier" onclick={importer}>Importer</button>
  <button class="btn" title="À copier quand quelque chose ne marche pas" {@attach here('help')} onclick={diagnostic}>Diagnostic</button>
</div>
{#if note}<p class="mut" role="status">{note}</p>{/if}

<style>
  h2 { font-size: 16px; font-weight: 600; margin: 16px 0 2px; }
  h2:first-child { margin-top: 4px; }
  .key:disabled { opacity: .5; cursor: default; }
  .none { color: var(--mut); border-color: var(--edge); }
  .even { grid-auto-columns: auto; }
  label.row { cursor: pointer; }
</style>
