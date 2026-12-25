# ModuloFus : cahier des charges

Date : 25 décembre 2026. État : à valider.
« Décidé » = choix de l'utilisateur. « Proposé » = choix de Claude, à corriger si besoin.

## Intention

Une boîte à outils Windows pour Dofus 3, pour un seul joueur en multicompte. Chaque outil est un module qu'on active au besoin, dans sa propre fenêtre posée autour du jeu ou par-dessus. Elle remplace plusieurs logiciels séparés et dit vite s'il faut crafter ou acheter, quoi revendre et comment monter un métier.

## Objectifs (décidés)

- Changer de fenêtre Dofus avec un bouton de souris.
- Répéter le même clic sur toutes les fenêtres Dofus.
- Lire les prix en jeu, garder leur historique, comparer craft et HDV, copier un nom d'un clic.
- Trouver les meilleures recettes pour monter un métier.
- Lancer l'appli Ganymède officielle et l'aimanter aux autres fenêtres.
- Pouvoir ouvrir, aimanter, déplacer et mettre au premier plan (ou non) chaque module.
- Installation simple. Look A « Discret » de la maquette (`maquettes/index.html`).

## Hors périmètre

- Dofus Retro et Touch, macOS, comptes en ligne, partage de prix entre joueurs.
- Copie du code de Ganymède (sa licence l'interdit) ou de Prifus (aucune licence trouvée).
- Lecture des prix par le réseau : demandée en plus de l'écran, elle est reportée après l'étape 4 et aura son propre cahier des charges.

## Ce qui en ferait un échec

- Une décision craft/achat fondée sur un prix faux ou manquant sans que ce soit visible.
- Une action automatique : l'appli ne joue jamais seule. Un clic répété part toujours d'un vrai clic du joueur.
- Toute technique servant à cacher l'appli à Ankama, à modifier le jeu ou à lire sa mémoire.
- Une appli qui ralentit le jeu avec plusieurs Dofus ouverts.

## Risques connus

- **Règles d'Ankama :** non vérifiées, les sites étant inaccessibles pendant la conception. Le clic répété est la fonction la plus risquée pour les comptes. L'utilisateur a été prévenu et l'a choisi.
- **Tests :** Claude n'a ni Windows ni Dofus. L'utilisateur essaie chaque étape en jeu.
- **Plein écran exclusif :** les fenêtres posées sur le jeu peuvent y être invisibles. Mode conseillé : fenêtré ou plein écran fenêtré.
- **Droits administrateur :** si Dofus est lancé en administrateur, ModuloFus doit l'être aussi. L'appli le signale.

## Approches étudiées

1. **Tauri 2 (Rust + interface web)** : léger, fidèle à la maquette, affichage et calculs testables sous Linux. La partie Windows se teste seulement sous Windows. **Choisie par l'utilisateur.**
2. **C# / WPF** : à l'aise avec Windows, mais interface invisible pendant le développement.
3. **Electron** : même interface, mais bien plus lourd.

## La base

**Fenêtre principale.** Liste des modules avec un interrupteur. Un module désactivé ferme sa fenêtre et arrête son travail. La croix d'une fenêtre la masque seulement : le module continue, et un clic sur son nom la rouvre (proposé). Icône dans la zone de notification. Position, taille, épinglage et modules actifs sont retrouvés au lancement.

**Fenêtres de module.** Sans bordure Windows, barre de titre avec épingle et croix.
- Épingle active : toujours par-dessus Dofus. Inactive : fenêtre normale, qui peut passer derrière.
- Une fenêtre s'aimante à moins de 12 px d'une autre ou d'un bord d'écran. Plusieurs écrans et échelles d'affichage sont gérés.
- Déplacer la fenêtre principale entraîne le groupe qui lui est aimanté. Déplacer un module le détache (proposé).
- Une fenêtre restée hors écran revient à l'écran visible.

**Réglages.** Raccourcis, nom du serveur de jeu (un seul pour tous les comptes, décidé), taxe HDV (2 % proposés, à confirmer en jeu), âge d'alerte d'un prix (24 h proposées), export et import des données dans un fichier.

## Étape 1 : Fenêtres & souris

- Au lancement, propose les fenêtres dont le titre contient une version « 3.x » ; le joueur coche celles de ses personnages (décidé). Elles sont cochées d'avance la fois suivante. Une fenêtre ouverte ensuite est annoncée. Le nom du personnage est lu dans le titre. Le format exact du titre et le nom du programme sont à relever sur le PC de l'utilisateur.
- L'ordre des comptes se change par glisser-déposer et reste mémorisé par personnage.
- Actions réglables sur un bouton de souris ou une touche : fenêtre suivante, précédente, ou un compte précis. Par défaut, bouton latéral 5 pour suivante et 4 pour précédente (proposé).
- Un bouton attribué est capté seulement si Dofus ou ModuloFus est au premier plan. Ailleurs, il garde son rôle normal.

**Même clic partout**
- Désactivé à chaque lancement. Interrupteur dans le module et raccourci d'arrêt (F8 proposé). Témoin bien visible quand il est actif, dans la fenêtre principale, le module et l'icône de notification.
- Quand le joueur fait un clic gauche dans une fenêtre Dofus, le clic est refait dans chaque autre fenêtre Dofus non réduite et cochée, à la même position relative.
- Clic gauche simple seulement : ni glisser, ni clic droit, ni clavier.
- Les clics produits par ModuloFus ne sont jamais répétés à leur tour.
- **Premier essai à faire en jeu** (les deux méthodes sont fournies, au choix dans les réglages) : envoyer le clic à une fenêtre en arrière-plan. Si Dofus l'ignore, afficher tour à tour chaque fenêtre, y cliquer, puis revenir à la première. Si aucune des deux méthodes n'est fiable, on arrête cette fonction et on en parle avec l'utilisateur.

*Terminé quand :* avec trois comptes, l'utilisateur change de fenêtre à la souris, déplace, aimante et épingle les modules, retrouve sa disposition au redémarrage, et répète un clic sur les comptes cochés ou sait pourquoi c'est impossible.

## Étape 2 : Prix & craft

**Catalogue.** Objets, recettes, niveaux et métiers viennent des fichiers publiés par dofusdude (`dofus3-main`, version 3.8.4.9 lors de l'étude : 4 768 recettes, aucune boucle entre recettes). Téléchargés au premier lancement, gardés sur le PC, mis à jour quand une nouvelle version existe. Icônes téléchargées au besoin. Les données ne donnent pas la quantité produite par recette : on compte 1, modifiable à la main sur une recette.

**Lecture à l'écran.** Module actif et fiche d'objet ouverte en HDV : les prix par lot (1, 10, 100, 1000) et le prix moyen sont lus tout seuls, sans clic envoyé au jeu.
- Lecture uniquement de la fenêtre Dofus au premier plan, deux fois par seconde au plus, avec l'OCR français de Windows. S'il manque, l'appli explique comment l'ajouter.
- Une valeur est enregistrée quand deux lectures successives concordent.
- 182 noms français sont partagés par plusieurs objets : le niveau les départage, sinon l'appli demande lequel choisir.
- Un prix très éloigné du précédent (plus de 5 fois, dans un sens ou l'autre) est marqué « à vérifier ».
- Un prix peut toujours être saisi ou corrigé à la main.
- La lecture sera réglée sur des captures d'HDV fournies par l'utilisateur, gardées comme jeux d'essai.

**Fiche d'un objet.** Comme la maquette : ingrédients, coût du craft, prix HDV, décision et bénéfice de revente. Cliquer sur un nom le copie. Recherche par nom, favoris, icône et graphique de l'historique. Toutes les lectures sont conservées.

**Calculs**
- Achat d'une quantité : la combinaison de lots la moins chère qui couvre le besoin, surplus compris. Le surplus est affiché mais ne réduit pas le coût.
- Sous-craft : pour chaque ingrédient, le moins cher entre l'achat et le craft, à tous les niveaux.
- Option « Seulement mes métiers » (décidé), désactivée au départ (proposé) : le joueur saisit le meilleur niveau de chaque métier, tous comptes confondus. Un sous-craft impossible est alors acheté, et la fiche le signale. Si l'objet lui-même n'est pas faisable, la fiche l'indique à côté de la décision.
- Sans prix par lot, le prix moyen sert d'estimation, signalée comme telle. Sans aucun prix, le total est « incomplet » et aucune décision n'est donnée.
- Économie = prix HDV − coût du craft. Bénéfice = prix HDV × (1 − taxe) − coût du craft. Le prix HDV est celui du lot de 1. Pour un équipement, c'est l'annonce la moins chère, quels que soient ses jets (décidé). L'écran des équipements est donc lu en plus de celui des ressources.
- Un prix plus vieux que l'âge d'alerte est signalé, ainsi que la décision qui en dépend.

**Classement et liste de courses.** Les objets suivis sont triés par bénéfice en kamas ou en pourcentage. La liste de courses réunit plusieurs crafts, additionne les ingrédients, puis calcule les lots sur le total, avec le stock déjà possédé saisi à la main.

*Terminé quand :* ouvrir en HDV un objet et ses ingrédients remplit la fiche sans saisie, et le résultat est égal à un calcul fait à la main sur trois objets, dont un avec sous-craft.

## Étape 3 : Métiers

- Le joueur choisit un métier, son niveau actuel et le niveau visé. Tous les métiers ayant des recettes sont proposés. L'XP de récolte n'est pas comptée.
- Résultat : un plan par paliers (« 80 à 84 : 12 × Anneau Ouroboulos »), le coût total, le gain de revente et la liste de courses.
- Choix de la recette : le coût net par point d'XP le plus bas. Coût net = coût du craft − revente après taxe. Une option exclut la revente.
- Pour comparer les recettes, le coût d'un craft est calculé sur une série de 10, lots compris. Le coût total du plan est ensuite recalculé sur les quantités réelles (proposé).
- L'XP des sous-crafts du même métier n'est pas comptée, mais l'appli le signale (proposé). Le métier monté utilise le niveau saisi ici, même si l'option « Seulement mes métiers » est active.
- Limite d'exemplaires par objet (30 proposés, réglable), car l'HDV n'absorbe pas tout.
- Les recettes au prix incomplet sont écartées du plan. L'appli donne les ingrédients à consulter en HDV, en commençant par ceux qui débloquent le plus de recettes.
- Le niveau de la recette ne dépasse jamais celui du métier.

**Formule d'XP, à confirmer en jeu avant usage**
- XP d'un craft = 20 × niveau de l'objet ÷ ((niveau du métier − niveau de l'objet)^1,1 ÷ 10 + 1), arrondi en dessous, et 0 au-delà de 100 niveaux d'écart.
- Multiplié par le ratio de l'objet ÷ 100 quand les données en donnent un (−1 = pas de ratio).
- XP totale pour atteindre le niveau N = 10 × N × (N − 1).
- L'utilisateur relève l'XP de cinq crafts d'écarts différents. Tant que ce n'est pas confirmé, le module affiche « XP estimée ».

*Terminé quand :* les cinq relevés correspondent et le plan d'un métier sur 10 niveaux est cohérent avec un calcul à la main.

## Étape 4 : Ganymède

- L'appli Ganymède est installée par l'utilisateur. ModuloFus la trouve ou demande son emplacement, la lance, et retrouve sa fenêtre si elle est déjà ouverte.
- Sa fenêtre peut être aimantée, déplacée avec le groupe et mise au premier plan. Son contenu et ses fichiers ne sont pas touchés.
- Désactiver le module laisse Ganymède ouvert et rend sa fenêtre normale.

*Terminé quand :* la fenêtre de Ganymède suit le groupe et garde sa place au relancement.

## Construction

- Tauri 2, interface en TypeScript et Svelte, partie Windows en Rust (proposé). Base SQLite locale.
- Les calculs (lots, sous-crafts, métiers) et l'analyse du texte lu sont séparés de Windows, pour être testés automatiquement partout.
- Dépôt GitHub privé créé par l'utilisateur. GitHub Actions lance les tests et fabrique l'installeur `.exe` sur Windows. Il ne sera pas signé, donc Windows affichera un avertissement au premier lancement.
- L'appli contacte seulement GitHub et dofusdude pour les données du jeu. Aucune donnée de l'utilisateur n'est envoyée.
- Mise à jour de l'appli : télécharger le nouvel installeur, les données sont conservées.

## Laissé au constructeur

Structure du code, bibliothèques, méthode de capture d'écran, tolérance de reconnaissance des noms, détails d'affichage dans l'esprit du look A.

## À fournir par l'utilisateur

1. L'adresse du dépôt GitHub (avant l'étape 1).
2. Des captures d'HDV en plein écran, avec un équipement puis une ressource ouverts (avant l'étape 2).
3. Cinq relevés d'XP de craft (avant la fin de l'étape 3).
