# ModuloFus

Boîte à outils Windows pour Dofus 3. Une petite barre d'icônes ouvre les modules que tu as activés, chacun dans une fenêtre qui se replie, s'aimante aux autres et reste ou non par-dessus le jeu. **Écoute réseau**, **Lecture automatique** et **Prix partagés** travaillent en arrière-plan et s'activent dans les réglages.

| Fenêtre | Onglet | À quoi ça sert |
|---|---|---|
| Prix & craft | | crafter ou acheter, revente ou brisage après taxe, historique, liste de courses et tournée d'achats objet par objet |
| Bons plans | À crafter | les crafts les plus rentables d'après tes prix, ton stock et tes ventes, et la fournée du jour prête à mettre aux courses |
| | À acheter | tes objets suivis à bon prix, les prix qui bougent, les équipements sous-cotés d'après leurs jets et les lots à redécouper |
| | Mon stock | quoi vendre, briser ou fabriquer avec ce que tu possèdes, et une tournée de vente objet par objet |
| | Métiers | les recettes les moins chères pour monter un métier, bonus de l'Almanax compris |
| Ventes | Achats & ventes | journal de l'HDV rempli tout seul, bilan réel, et ce qui s'est vendu pendant ton absence |
| | Prix à mettre | dans l'onglet Vente de l'HDV, copie le bon prix pour la quantité affichée dès que tu cliques sur un objet, et liste les ventes à revoir. Plus sûr avec l'Écoute réseau |
| | Session | kamas gagnés par heure, et ta fortune : kamas, stock et ventes en cours de tous tes personnages, jour par jour |
| Brisage | | quoi briser, avec quel focus, à partir de quel coefficient, et quelles runes fusionner |
| Recherche | Partout | Ctrl + Maj + F, à tout moment : objets avec image et prix, lieux, donjons, quêtes, réglages, et de quoi lancer une tournée ou un minuteur |
| | Lieux | PNJ, zaaps, donjons, ateliers et tes propres lieux : un clic copie `/travel x,y` |
| | Quêtes | étapes et positions de chaque quête, trajet en un clic, lien vers son guide |
| Où trouver | Récolte | où pousse chaque ressource, zones les plus fournies, circuit à suivre carte par carte |
| | Butin | quels monstres donnent une ressource, ou où la récolter |
| Chasse au trésor | | l'outil de DofusDB dans une fenêtre devant le jeu |
| Donjons | | boss, résistances, clé, butin, succès, rentabilité |
| Almanax | | offrande du jour et des suivants pour toute l'équipe, moins ton stock, avec son coût |
| Ganymède | | lancer l'appli officielle et placer sa fenêtre |
| Fenêtres & souris | | passer d'un compte à l'autre, ranger les fenêtres à l'écran, aller à celle qui appelle, répéter un clic |
| Pense-bête | Notes | notes et tâches quotidiennes ou hebdomadaires |
| | Minuteurs | un son et un bandeau quand c'est fini |

En haut de la barre, **Que faire maintenant** donne cinq choses au plus, la plus payante d'abord.

Sans fenêtre, dans les **Réglages** :

| En arrière-plan | À quoi ça sert |
|---|---|
| Écoute réseau | prix, stock, kamas, achats et ventes exacts, en écoutant Dofus (coupé au départ ; un bouton installe [Npcap](https://npcap.com), le pilote gratuit nécessaire) |
| Lecture automatique | prix au survol, offres de l'HDV, achats et ventes du chat, petite fenêtre de prix par-dessus l'objet |
| Prix partagés | les prix d'HDV vus par les joueurs de ton serveur, si tu l'actives |

Les prix se relèvent tout seuls : ModuloFus lit l'image de tes fenêtres Dofus, avec la reconnaissance de texte de Windows. Rien n'est cliqué, rien n'est envoyé, aucune image n'est gardée. Ankama n'a pas validé ce type d'outil.

L'**Écoute réseau** va plus loin : il lit les messages que Dofus reçoit sur ton PC, sans rien envoyer ni modifier. Il est coupé au départ. Ankama peut le voir comme une infraction, à toi de décider. Après une mise à jour du jeu, il peut ne plus rien reconnaître : la lecture d'écran prend alors le relais.

Les données viennent des fichiers du jeu (version 3.8.4.9), publiés par [dofusdude](https://github.com/dofusdude/dofus3-main) et [dofus-sqlite](https://github.com/ledouxm/dofus-sqlite), et appartiennent à Ankama. Un PNJ sans position dans ces fichiers n'apparaît pas : environ 2 000 noms sur 6 500 sont situés.

## Installer

Pour un ami qui débute, une page suffit : [ModuloFus, pour commencer](docs/pour-un-ami.md).

1. Lance `ModuloFus_…-setup.exe`.
2. Windows peut afficher « Windows a protégé votre ordinateur », car le programme n'est pas signé : **Informations complémentaires**, puis **Exécuter quand même**.
3. Coche les fenêtres de tes personnages. ModuloFus propose celles dont le titre contient une version « 3.x ». Aux lancements suivants, il les reprend tout seul et ne demande que pour un personnage jamais vu. Pour changer : **Fenêtres & souris > Choisir mes fenêtres**.
4. Mets Dofus en mode fenêtré. En plein écran exclusif, les fenêtres de ModuloFus peuvent rester cachées.

ModuloFus n'envoie aucune donnée sur toi, écoute réseau comprise. Si tu actives **Prix partagés**, il envoie les prix que tu vois en HDV (objet, lot, prix, heure, serveur de jeu) avec une empreinte anonyme qui change chaque jour : jamais ton pseudo, tes kamas, ton stock ni tes ventes. Il va sur Internet seulement pour ses mises à jour et les prix partagés (partage.modulofus.workers.dev), la chasse au trésor (dofusdb.fr, si tu l'ouvres), les images des objets (dofusdu.de, qui voit donc quelles images sont demandées, jamais tes quantités ni tes prix), Npcap (npcap.com, si tu l'installes) et, à l'installation, pour WebView2 (Microsoft) si ton PC ne l'a pas.

## Un souci ?

- **Aucun prix copié dans l'HDV** : ouvre **Ventes > Prix à mettre**, il dit ce qui manque.
- **Les fenêtres de ModuloFus restent cachées** : mets Dofus en mode fenêtré.
- **Rien n'arrive par l'écoute réseau** : regarde **Réglages > Écoute réseau**. Il manque peut-être Npcap, ou Dofus vient de changer de version.
- **Autre chose** : **Réglages > Diagnostic** copie un texte. Envoie-le à la personne qui t'a donné ModuloFus. Il ne contient ni nom de personnage, ni titre de fenêtre, ni nom de session Windows.

## Mises à jour

ModuloFus compare sa version à la dernière publiée sur son serveur. S'il y en a une plus récente, il la télécharge, vérifie son empreinte et l'installe au lancement ou à la fermeture, jamais pendant que tu joues. Tout se coupe dans les **Réglages**, avec **Mises à jour automatiques**.

## Même clic partout

**Cette fonction peut te valoir une sanction d'Ankama, à toi de décider.** Elle est coupée à chaque lancement, et F8 l'arrête à tout moment. Seul le clic gauche simple est répété, jamais sans un vrai clic de ta part. Donne la même taille à toutes tes fenêtres Dofus, sinon le clic peut tomber à côté.

Si les autres comptes ne réagissent pas, va dans **Réglages** et choisis **Fenêtre par fenêtre**.

## Ganymède

ModuloFus lance l'appli [Ganymède](https://ganymede-app.com) officielle, à installer à part, et place sa fenêtre avec les autres. Il ne touche pas à son contenu.

## Développer

`npm ci`, puis `npm test`, `npm run check` et `cargo test -p modulofus-core` partout. Sous Windows : `cargo test --workspace -- --test-threads=1` et `npm run tauri dev`.

Publier une version : remplir `CHANGELOG.md`, `node tools/version.mjs 0.1.4`, puis fusionner dans `main`. GitHub fabrique et teste l'installeur, puis l'envoie sur le serveur de téléchargement. Le serveur est dans `server/` : il ne reçoit un installeur que de cette publication, signée par GitHub. Ses tests : `npm i && npm test` dans ce dossier.

- `crates/core` : les décisions, sans Windows
- `crates/win` : souris, clavier, fenêtres et moteur
- `crates/update` : recherche et vérification des mises à jour
- `src-tauri` : l'appli et ses fenêtres
- `tools` : fabrication des données à partir des fichiers du jeu
- `ui` : l'interface (`npm run dev`, puis `localhost:1420/#windows` pour voir un module)
