# ModuloFus

Boîte à outils Windows pour Dofus 3. Chaque outil est un module qu'on active au besoin, dans une fenêtre qui s'aimante aux autres et reste ou non par-dessus le jeu.

**Disponible :** Fenêtres & souris. **À venir :** Prix & craft, Métiers, Ganymède.

## Installer

1. Lance `ModuloFus_…-setup.exe`.
2. Windows peut afficher « Windows a protégé votre ordinateur », car le programme n'est pas signé : **Informations complémentaires**, puis **Exécuter quand même**.
3. Mets Dofus en mode fenêtré. En plein écran exclusif, les fenêtres de ModuloFus peuvent rester cachées.

ModuloFus n'envoie rien sur Internet, sauf l'installation de WebView2 (Microsoft) si ton PC ne l'a pas.

## Même clic partout

**Cette fonction peut te valoir une sanction d'Ankama, à toi de décider.** Elle est coupée à chaque lancement, et F8 l'arrête à tout moment. Seul le clic gauche simple est répété, jamais sans un vrai clic de ta part. Donne la même taille à toutes tes fenêtres Dofus, sinon le clic peut tomber à côté.

Si les autres comptes ne réagissent pas, va dans **Réglages** et choisis **Fenêtre par fenêtre**.

## Développer

`npm ci`, puis `npm test`, `npm run check` et `cargo test -p modulofus-core` partout. Sous Windows : `cargo test --workspace -- --test-threads=1` et `npm run tauri dev`.

- `crates/core` : les décisions, sans Windows
- `crates/win` : souris, clavier, fenêtres et moteur
- `src-tauri` : l'appli et ses fenêtres
- `ui` : l'interface (`npm run dev`, puis `localhost:1420/#windows` pour voir un module)
