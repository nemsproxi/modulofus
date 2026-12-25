# ModuloFus, étape 1 (base, Fenêtres & souris) : plan de construction

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** un installeur Windows de ModuloFus avec ses fenêtres aimantées et épinglables, le changement de fenêtre Dofus à la souris et la répétition d'un clic sur les comptes cochés.

**Architecture:** toutes les décisions (aimantation, ordre des comptes, rôle d'un bouton, cibles d'un clic) sont dans `crates/core`, sans appel à Windows, donc testables sous Linux. `src-tauri` ne fait qu'observer Windows, demander une décision à `core` et l'appliquer. Chaque module est une fenêtre Tauri qui affiche un composant Svelte.

**Tech Stack:** Rust 1.100, Tauri 2.13, crate `windows` 0.101, Svelte 5, TypeScript, Vite, Vitest, GitHub Actions `windows-latest`.

**Spec:** `docs/superpowers/specs/2026-12-25-modulofus-design.md`

Les étapes 2 à 4 du cahier des charges auront chacune leur plan. Le serveur, la taxe et l'âge d'alerte arrivent avec l'étape 2, qui s'en sert.

## Global Constraints

- Textes affichés en français. Look A « Discret » de `maquettes/index.html` (`[data-look=a]`).
- Aimantation à moins de 12 px (pixels logiques, multipliés par l'échelle de l'écran).
- « Même clic partout » est désactivé à chaque lancement. F8 le coupe, quelle que soit la fenêtre active.
- Clic gauche simple seulement : ni glisser, ni clic droit, ni clavier. Un clic simulé n'est jamais répété.
- Un bouton attribué est capté seulement si Dofus ou ModuloFus est au premier plan.
- Interdit : lire la mémoire du jeu, modifier le jeu, cacher l'appli, agir sans vrai clic du joueur.
- Aucune connexion réseau à l'étape 1.
- `crates/core` ne dépend pas de `windows` ni de `tauri`.

## Review Focus

1. Un compte se ferme entre deux actions : il est sauté, sans erreur ni blocage (tâches 4 et 7).
2. Clic sur une fenêtre ModuloFus posée sur Dofus pendant la répétition : il n'est pas répété (tâche 5).
3. Un écran est débranché entre deux lancements : les fenêtres reviennent sur un écran visible (tâche 3).
4. Le fichier de réglages est abîmé : l'appli démarre avec les valeurs par défaut et garde l'ancien fichier (tâche 6).
5. Deux fenêtres Dofus sans personnage (écran de connexion, même titre) : le passage de l'une à l'autre marche quand même (tâche 4).

## Fichiers

| Fichier | Rôle |
|---|---|
| `crates/core/src/geometry.rs` | rectangles, aimantation, groupe, retour à l'écran |
| `crates/core/src/accounts.rs` | nom du personnage, ordre, suivant et précédent |
| `crates/core/src/input.rs` | déclencheurs, actions, décision pour chaque événement |
| `crates/core/src/repeat.rs` | cibles et positions d'un clic répété |
| `crates/core/src/settings.rs` | réglages, lecture et écriture du fichier |
| `crates/essai-clic/src/main.rs` | programme d'essai à lancer sur le PC de l'utilisateur |
| `src-tauri/src/win/{dofus,hook,click,snap}.rs` | seuls fichiers qui appellent Windows |
| `src-tauri/src/{main,state,panels,commands,tray}.rs` | appli, fenêtres de module, commandes, icône |
| `ui/src/{main.ts,api.ts,theme.css}`, `ui/src/lib/*.svelte` | interface |
| `.github/workflows/build.yml` | tests et installeur |

---

### Task 1: Squelette et fabrication sous Windows

**Files:**
- Create: `Cargo.toml` (workspace), `crates/core/`, `src-tauri/`, `ui/`, `package.json`, `.gitignore`, `README.md`, `.github/workflows/build.yml`

**Interfaces:**
- Produces: `cargo test -p modulofus-core`, `npm test`, `npm run check`, `npm run build`. Identifiant Tauri `fr.modulofus.app`, nom `ModuloFus`.

- [ ] **Step 1:** Créer le workspace avec `modulofus-core` (bibliothèque vide) et `src-tauri` (une fenêtre « ModuloFus » qui affiche ce nom). `src-tauri` ne compile les fichiers `win/` que sous `cfg(windows)`.
- [ ] **Step 2:** Écrire `build.yml`. À chaque push et pull request : `cargo test -p modulofus-core` et `npm test` sous `ubuntu-latest`, puis, sous `windows-latest`, `cargo clippy --workspace -- -D warnings` et `npm run tauri build -- --bundles nsis`. L'installeur est déposé en artefact `ModuloFus-installeur`.
- [ ] **Step 3:** Lancer `cargo test -p modulofus-core && npm test && npm run build`. Attendu : code de sortie 0.
- [ ] **Step 4:** Commit `chore: squelette et fabrication Windows`, push, puis vérifier que les deux jobs GitHub sont verts et que l'artefact existe.

### Task 2: Essai du clic sur le PC de l'utilisateur

Cet essai décide de la tâche 7. Les tâches 3 à 6 peuvent avancer en attendant le résultat.

**Files:**
- Create: `crates/essai-clic/Cargo.toml`, `crates/essai-clic/src/main.rs`
- Modify: `.github/workflows/build.yml` (artefact `essai-clic`)

**Interfaces:**
- Produces: `essai-clic.txt`, avec pour chaque fenêtre : nom du programme, titre exact, classe, taille, droits administrateur. Puis le résultat (`oui`, `non`) des méthodes `arriere-plan` et `premier-plan`.

- [ ] **Step 1:** Lister les fenêtres visibles dont le programme contient `dofus` (sans tenir compte des majuscules), avec les informations ci-dessus.
- [ ] **Step 2:** Déroulé en console, en français. L'utilisateur choisit la fenêtre à tester, place sa souris dessus à un endroit sans risque (une case où marcher) et appuie sur Entrée. Il remet une autre fenêtre devant, puis le programme clique au même endroit :
  - méthode `arriere-plan` : `PostMessageW` avec `WM_MOUSEMOVE`, `WM_LBUTTONDOWN`, `WM_LBUTTONUP`, coordonnées dans la zone cliente ;
  - méthode `premier-plan` : activer la fenêtre, `SendInput`, puis réactiver la précédente.
  Après chacune : « Ton personnage a-t-il bougé ? (o/n) ».
- [ ] **Step 3:** Compiler par GitHub Actions. Attendu : artefact `essai-clic` contenant `essai-clic.exe`.
- [ ] **Step 4:** Commit `feat: programme d'essai du clic`. Envoyer le lien à l'utilisateur et lui demander `essai-clic.txt`.
- [ ] **Step 5:** Noter le résultat dans le cahier des charges, section « Même clic partout ». Si les deux méthodes échouent, retirer la répétition des tâches 5, 7 et 8 et prévenir l'utilisateur avant de continuer.

### Task 3: Aimantation et placement

**Files:**
- Create: `crates/core/src/geometry.rs` (tests dans le même fichier)

**Interfaces:**
- Produces:
```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
pub fn snap(moving: Rect, others: &[Rect], screens: &[Rect], distance: i32) -> Rect;
pub fn attached_group(rects: &[Rect], root: usize) -> Vec<usize>; // sans root, ordre croissant
pub fn bring_back(rect: Rect, screens: &[Rect]) -> Rect;          // screens[0] = écran principal
```

- [ ] **Step 1: Tests**
```rust
const S: Rect = Rect { x: 0, y: 0, w: 1920, h: 1080 };
fn r(x: i32, y: i32, w: i32, h: i32) -> Rect { Rect { x, y, w, h } }

#[test] fn colle_au_bord_droit_du_voisin() { assert_eq!(snap(r(309, 100, 200, 100), &[r(100, 100, 200, 300)], &[S], 12), r(300, 100, 200, 100)); }
#[test] fn ne_colle_pas_a_12_px() { assert_eq!(snap(r(312, 500, 200, 100), &[r(100, 480, 200, 300)], &[S], 12).x, 312); }
#[test] fn ignore_un_voisin_loin_en_hauteur() { assert_eq!(snap(r(309, 700, 200, 100), &[r(100, 100, 200, 300)], &[S], 12).x, 309); }
#[test] fn colle_au_bord_de_l_ecran() { assert_eq!(snap(r(1715, 5, 200, 100), &[], &[S], 12), r(1720, 0, 200, 100)); }
#[test] fn prend_le_bord_le_plus_proche() { assert_eq!(snap(r(306, 100, 200, 100), &[r(100, 100, 200, 100), r(311, 210, 50, 50)], &[S], 12).x, 300); }
#[test] fn groupe_de_proche_en_proche() { assert_eq!(attached_group(&[r(0,0,100,100), r(100,0,100,100), r(200,50,100,100), r(500,0,100,100)], 0), vec![1, 2]); }
#[test] fn un_simple_coin_n_attache_pas() { assert!(attached_group(&[r(0,0,100,100), r(100,100,100,100)], 0).is_empty()); }
#[test] fn revient_si_ecran_debranche() { assert_eq!(bring_back(r(2500, 200, 300, 400), &[S]), r(1604, 200, 300, 400)); }
#[test] fn ne_bouge_pas_si_visible() { assert_eq!(bring_back(r(1700, 200, 300, 400), &[S]), r(1700, 200, 300, 400)); }
#[test] fn plus_grande_que_l_ecran() { assert_eq!(bring_back(r(-3000, 0, 2500, 400), &[S]), r(16, 16, 2500, 400)); }
```
- [ ] **Step 2:** `cargo test -p modulofus-core geometry`. Attendu : échec de compilation, fonctions absentes.
- [ ] **Step 3:** Écrire les trois fonctions.
  - `snap` traite X et Y séparément. Un voisin compte sur un axe s'il est à moins de `distance` de `moving` sur l'autre axe. À écart égal, le voisin passe avant l'écran.
  - `bring_back` : la fenêtre est visible si au moins 60 × 20 px de ses 40 px du haut sont sur un écran. Sinon, elle est ramenée au plus près dans l'écran principal avec 16 px de marge ; si elle n'y tient pas sur un axe, elle est placée à 16 px sur cet axe.
- [ ] **Step 4:** Même commande. Attendu : 10 tests réussis.
- [ ] **Step 5:** Commit `feat: aimantation et placement des fenêtres`.

### Task 4: Comptes Dofus

**Files:**
- Create: `crates/core/src/accounts.rs`

**Interfaces:**
- Produces:
```rust
pub type WindowId = isize;
pub struct GameWindow { pub id: WindowId, pub title: String, pub minimized: bool }
pub struct Account { pub id: WindowId, pub name: Option<String>, pub minimized: bool } // None = écran de connexion
pub fn character_name(title: &str) -> Option<String>;
pub fn sort_accounts(open: Vec<GameWindow>, order: &[String]) -> Vec<Account>;
pub fn step(accounts: &[Account], active: Option<WindowId>, last: Option<WindowId>, forward: bool) -> Option<WindowId>;
```
- `order` vient des réglages. Un personnage inconnu est ajouté à la fin, par `id` croissant.

- [ ] **Step 1: Tests** (`w(id, titre)` et `ids(&accounts)` sont des aides de test)
```rust
#[test] fn lit_le_nom() { assert_eq!(character_name("Kiwi-Bleu - Iop - 3.8.4.9 - Release"), Some("Kiwi-Bleu".into())); }
#[test] fn connexion_sans_nom() { assert_eq!(character_name("Dofus"), None); assert_eq!(character_name("Dofus - 3.8.4.9 - Release"), None); assert_eq!(character_name(""), None); }
#[test] fn suit_l_ordre_choisi() { assert_eq!(ids(&sort_accounts(vec![w(1,"A - Iop - 3"), w(2,"B - Cra - 3"), w(3,"C - Eni - 3")], &["C".into(), "A".into()])), [3, 1, 2]); }
#[test] fn boucle() { let a = trois(); assert_eq!(step(&a, Some(3), None, true), Some(1)); assert_eq!(step(&a, Some(1), None, false), Some(3)); }
#[test] fn repart_du_dernier_compte_vu() { assert_eq!(step(&trois(), None, Some(2), true), Some(3)); }
#[test] fn dernier_compte_ferme() { assert_eq!(step(&trois(), None, Some(99), true), Some(1)); }
#[test] fn deux_ecrans_de_connexion() { let a = sort_accounts(vec![w(8,"Dofus"), w(5,"Dofus")], &[]); assert_eq!(ids(&a), [5, 8]); assert_eq!(step(&a, Some(5), None, true), Some(8)); }
#[test] fn aucun_compte() { assert_eq!(step(&[], None, None, true), None); }
```
- [ ] **Step 2:** `cargo test -p modulofus-core accounts`. Attendu : échec de compilation.
- [ ] **Step 3:** Écrire les fonctions. Le nom est le texte avant le premier ` - ` (espaces compris). Il vaut `None` si ce texte est `Dofus` ou vide. Ajuster les titres des tests à ceux d'`essai-clic.txt` dès qu'il est reçu.
- [ ] **Step 4:** Même commande. Attendu : 8 tests réussis.
- [ ] **Step 5:** Commit `feat: ordre et passage entre comptes`.

### Task 5: Décision pour chaque clic ou touche

**Files:**
- Create: `crates/core/src/input.rs`, `crates/core/src/repeat.rs`

**Interfaces:**
- Consumes: `WindowId`, `Account`
- Produces:
```rust
pub enum MouseButton { Left, Right, Middle, X1, X2 }
pub enum Trigger { Mouse(MouseButton), Key { vk: u16, ctrl: bool, alt: bool, shift: bool } } // Eq, Hash, serde
pub enum Action { Next, Previous, Account(String), StopRepeat }
pub enum Foreground { Dofus(WindowId), ModuloFus, Other }
pub struct InputEvent { pub trigger: Trigger, pub down: bool, pub x: i32, pub y: i32, pub time_ms: u32, pub injected: bool, pub under_cursor: Option<WindowId> }
pub enum Decision { Pass, Swallow, Run(Action), Repeat { source: WindowId, x: i32, y: i32 } } // Run avale aussi l'événement
pub struct Router { /* privé */ }
impl Router {
    pub fn new(bindings: Vec<(Trigger, Action)>) -> Result<Self, BindingError>;
    pub fn set_repeat(&mut self, on: bool);
    pub fn repeat(&self) -> bool; // faux après new
    pub fn route(&mut self, event: &InputEvent, foreground: Foreground) -> Decision;
}
pub enum BindingError { Duplicate(Trigger), Reserved(Trigger) } // clic gauche et clic droit réservés
// repeat.rs
pub struct Client { pub id: WindowId, pub w: i32, pub h: i32 }
pub fn map_point(x: i32, y: i32, from: &Client, to: &Client) -> (i32, i32);
pub fn same_shape(a: &Client, b: &Client) -> bool; // rapport largeur/hauteur à 1 % près
pub fn targets(source: WindowId, accounts: &[Account], unchecked: &[String]) -> Vec<WindowId>;
```

- [ ] **Step 1: Tests de `Router`**, un test par ligne :

| Nom | Situation | Attendu |
|---|---|---|
| `x2_suivante` | X2 appuyé, Dofus devant | `Run(Next)` |
| `x2_relache_avale` | X2 relâché après le précédent | `Swallow` |
| `x2_hors_jeu` | X2 appuyé puis relâché, autre appli devant | `Pass`, `Pass` |
| `clic_repete` | répétition active, gauche appuyé puis relâché à 3 px et 90 ms, sur la fenêtre Dofus 1 | `Pass`, `Repeat { source: 1, x, y }` avec le point d'appui |
| `glisser` | même chose, relâché à 9 px | `Pass` |
| `clic_long` | même chose, relâché après 501 ms | `Pass` |
| `clic_simule` | même chose, `injected` vrai | `Pass` |
| `clic_sur_modulofus` | Dofus devant, `under_cursor` = une autre fenêtre | `Pass` |
| `inactif_au_depart` | `Router::new`, clic simple | `Pass` |
| `f8_coupe_partout` | répétition active, F8, autre appli devant | `Run(StopRepeat)`, puis `repeat()` faux |
| `f8_libre_si_inactif` | répétition inactive, F8 | `Pass` |
| `doublon` | deux actions sur X2 | `Err(Duplicate(..))` |
| `clic_gauche_reserve` | une action sur le clic gauche | `Err(Reserved(..))` |

- [ ] **Step 2: Tests de `repeat`**
```rust
#[test] fn meme_position_relative() { assert_eq!(map_point(400, 300, &c(1, 1600, 900), &c(2, 800, 450)), (200, 150)); }
#[test] fn reste_dans_la_fenetre() { assert_eq!(map_point(1599, 899, &c(1, 1600, 900), &c(2, 100, 100)), (99, 99)); }
#[test] fn formes_differentes() { assert!(!same_shape(&c(1, 1600, 900), &c(2, 800, 600))); assert!(same_shape(&c(1, 1600, 900), &c(2, 1601, 900))); }
#[test] fn cibles() { /* comptes 1 A, 2 B réduit, 3 C décoché, 4 D */ assert_eq!(targets(1, &quatre(), &["C".into()]), vec![4]); }
```
- [ ] **Step 3:** `cargo test -p modulofus-core`. Attendu : échec de compilation sur `input` et `repeat`.
- [ ] **Step 4:** Écrire les deux fichiers. Clic simple = 8 px et 500 ms au plus. `x` et `y` sont en coordonnées d'écran dans `InputEvent` et `Repeat`, et en coordonnées de zone cliente dans `map_point` (arrondi en dessous, borné à la zone).
- [ ] **Step 5:** Même commande. Attendu : tous les tests réussis.
- [ ] **Step 6:** Commit `feat: raccourcis et répétition du clic (décisions)`.

### Task 6: Réglages enregistrés

**Files:**
- Create: `crates/core/src/settings.rs`

**Interfaces:**
- Consumes: `Rect`, `Trigger`, `Action`
- Produces:
```rust
pub enum ModuleId { Windows, Craft, Jobs, Ganymede } // serde : "windows", "craft", "jobs", "ganymede"
pub struct PanelState { pub enabled: bool, pub visible: bool, pub pinned: bool, pub rect: Option<Rect> }
pub struct Settings { pub version: u32, pub launcher: PanelState, pub panels: BTreeMap<ModuleId, PanelState>,
    pub bindings: Vec<(Trigger, Action)>, pub order: Vec<String>, pub repeat_unchecked: Vec<String> }
impl Default for Settings;
pub fn load(path: &Path) -> (Settings, Option<String>); // Option = avertissement à afficher
pub fn save(path: &Path, settings: &Settings) -> io::Result<()>;
pub fn import(path: &Path) -> Result<Settings, String>;
```
- Défauts : version 1, X2 = `Next`, X1 = `Previous`, F8 = `StopRepeat`, tout épinglé, module `Windows` activé et visible, les autres désactivés. L'état de la répétition n'est pas dans `Settings`.

- [ ] **Step 1: Tests** avec un dossier temporaire :
  - `aller_retour` : `save` puis `load` rend les mêmes réglages, sans avertissement ;
  - `premier_lancement` : fichier absent, valeurs par défaut, sans avertissement ;
  - `fichier_abime` : contenu `{oups`, valeurs par défaut, avertissement, et `settings.abime.json` contient `{oups` ;
  - `champ_manquant` : `{"version":1}` rend les valeurs par défaut ;
  - `import_refuse` : `import` sur un fichier abîmé rend `Err` et ne modifie pas les réglages en place ;
  - `import_version_future` : `{"version":99}` rend `Err`.
- [ ] **Step 2:** `cargo test -p modulofus-core settings`. Attendu : échec de compilation.
- [ ] **Step 3:** Écrire le fichier. `save` écrit à côté puis renomme, pour ne jamais laisser un fichier à moitié écrit.
- [ ] **Step 4:** Même commande. Attendu : 6 tests réussis. Commit `feat: réglages enregistrés`.

### Task 7: Liaison avec Windows

**Files:**
- Create: `src-tauri/src/win/{mod,dofus,hook,click,snap}.rs`, `src-tauri/src/{state,panels,commands,tray}.rs`
- Modify: `src-tauri/src/main.rs`, `src-tauri/capabilities/default.json`

**Interfaces:**
- Consumes: tout `modulofus-core`, la méthode retenue à la tâche 2
- Produces, commandes appelées par l'interface :
```rust
get_state() -> AppState
set_enabled(id: ModuleId, on: bool); show_panel(id: ModuleId); hide_panel(id: ModuleId)
set_pinned(label: String, on: bool)          // label = "launcher" ou l'identifiant du module
activate(id: WindowId); set_order(names: Vec<String>); set_checked(name: String, on: bool)
set_repeat(on: bool); capture_trigger() -> Option<Trigger>   // Échap = None
set_binding(action: Action, trigger: Option<Trigger>) -> Result<(), String>
export_settings(path: String) -> Result<(), String>; import_settings(path: String) -> Result<(), String>
```
- `AppState { settings, accounts: Vec<AccountView { id, name, minimized, active, checked, same_shape }>, repeat: bool, needs_admin: bool, warning: Option<String> }`. Événement `state` envoyé à toutes les fenêtres à chaque changement.

- [ ] **Step 1: `dofus.rs`.** Lister les fenêtres du programme relevé à la tâche 2 et rafraîchir chaque seconde. `activate` restaure une fenêtre réduite, puis `SetForegroundWindow` ; en cas de refus, réessayer avec `AttachThreadInput`. Une fenêtre fermée est ignorée (`IsWindow`). `needs_admin` est vrai si Dofus est en administrateur et pas ModuloFus.
- [ ] **Step 2: `hook.rs`.** `WH_MOUSE_LL` et `WH_KEYBOARD_LL` sur un fil dédié avec sa boucle de messages. Le crochet appelle `Router::route`, envoie `Run` et `Repeat` à un second fil, et rend la main sans attendre. `injected` vient de `LLMHF_INJECTED` et `LLKHF_INJECTED`. Module désactivé : crochets retirés.
- [ ] **Step 3: `click.rs`.** Appliquer `targets` et `map_point` avec la méthode retenue. File de 5 clics au plus, vidée par `StopRepeat`. Une cible fermée entre-temps est sautée.
- [ ] **Step 4: `snap.rs`.** Sous-classer les fenêtres ModuloFus. À `WM_ENTERSIZEMOVE`, mémoriser l'écart entre la souris et la fenêtre, et `attached_group` si c'est la fenêtre principale. À `WM_MOVING`, repartir de la souris (et non du rectangle reçu, sinon la fenêtre reste collée), appliquer `snap` et déplacer le groupe avec `DeferWindowPos`. À `WM_EXITSIZEMOVE`, enregistrer.
- [ ] **Step 5: `panels.rs` et `tray.rs`.** Fenêtres sans bordure ni ombre Windows, absentes de la barre des tâches sauf la principale. `bring_back` au lancement et quand les écrans changent. Croix d'un module = `hide_panel` ; croix de la fenêtre principale = masquer vers l'icône. Menu de l'icône : Ouvrir, Couper le même clic, Quitter. L'icône change quand la répétition est active. Un second lancement affiche l'appli déjà ouverte.
- [ ] **Step 6: Test Windows automatique** `src-tauri/tests/windows.rs`, lancé par GitHub Actions : ouvrir deux fenêtres de test, vérifier que la liste les trouve, que `activate` change la fenêtre active, qu'une fenêtre fermée ne provoque pas d'erreur et que la méthode de clic retenue livre un clic à la bonne position. Ajouter `cargo test --workspace` au job Windows.
- [ ] **Step 7:** Push. Attendu : job Windows vert. Commit `feat: fenêtres Dofus, raccourcis et aimantation sous Windows`.

### Task 8: Interface

**Files:**
- Create: `ui/src/api.ts`, `ui/src/theme.css`, `ui/src/lib/{Frame,Launcher,WindowsModule,Settings}.svelte`, `ui/src/lib/*.test.ts`
- Modify: `ui/src/main.ts` (choix du composant selon le nom de la fenêtre)

**Interfaces:**
- Consumes: commandes et événement `state` de la tâche 7. `api.ts` reproduit ces types et fournit un faux `AppState` quand la page est ouverte hors de Tauri, pour les tests et les captures.

- [ ] **Step 1: Tests Vitest** avec les commandes remplacées par des espions :
  - cliquer sur l'interrupteur d'un module appelle `set_enabled` ; cliquer sur son nom appelle `show_panel` ;
  - Craft, Métiers et Ganymède sont grisés avec « Bientôt » ;
  - la croix d'un module appelle `hide_panel` et jamais `set_enabled` ;
  - un compte sans nom affiche « Non connecté » ;
  - répétition active : bandeau « Même clic partout actif, F8 pour couper » dans la fenêtre principale et dans le module ;
  - compte avec `same_shape` faux : « Taille différente, le clic peut tomber à côté » ;
  - `needs_admin` : « Dofus est lancé en administrateur. Relance ModuloFus en administrateur. » ;
  - erreur de `set_binding` affichée sous la ligne, ancien raccourci conservé.
- [ ] **Step 2:** `npm test`. Attendu : échecs, composants absents.
- [ ] **Step 3:** Écrire les composants à partir de la maquette. Barre de titre avec `data-tauri-drag-region`, épingle et croix. Comptes réordonnables par glisser-déposer et par clavier. Réglages : raccourcis (« Appuie sur un bouton ou une touche »), export et import.
- [ ] **Step 4:** `npm test && npm run check`. Attendu : tout réussi.
- [ ] **Step 5:** Captures Playwright des quatre écrans et comparaison avec la maquette A : aucun texte coupé à 100 %, 125 % et 150 %.
- [ ] **Step 6:** Commit `feat: interface de la base et du module Fenêtres & souris`.

### Task 9: Essai en jeu

**Files:**
- Create: `docs/essais/etape-1.md`
- Modify: `README.md` (installation, avertissement Windows, mode fenêtré conseillé, risque du clic répété)

- [ ] **Step 1:** Écrire la fiche d'essai, une case à cocher par ligne : trois comptes détectés avec leur nom ; boutons 4 et 5 en jeu, et inchangés dans le navigateur ; ordre conservé après redémarrage ; aimantation entre fenêtres et aux bords ; groupe qui suit la fenêtre principale ; épingle active et inactive ; croix puis réouverture ; clic répété sur les comptes cochés ; F8 ; répétition coupée au redémarrage ; fluidité du jeu inchangée.
- [ ] **Step 2:** Envoyer l'installeur et la fiche à l'utilisateur, puis corriger ce qu'il signale, avec un test dans `core` quand la cause s'y trouve.
- [ ] **Step 3:** L'étape 1 est terminée quand toutes les cases sont cochées, ou quand une case impossible a été acceptée par l'utilisateur.
