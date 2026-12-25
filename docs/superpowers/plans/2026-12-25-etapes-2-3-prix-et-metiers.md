# ModuloFus, étapes 2 et 3 (Prix & craft, Métiers) : plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans, tâche par tâche, tests d'abord.

**Goal:** calculer craft contre achat, revente, liste de courses et plan de métier à partir de prix saisis à la main, prêts à recevoir la lecture d'écran.

**Architecture:** tout le calcul est dans `crates/core` (`catalog`, `prices`, `cost`, `jobs`), réuni par `workshop::Workshop`, qui rend des vues prêtes à afficher. Les commandes Tauri ne font que transmettre.

**Spec:** `docs/superpowers/specs/2026-12-25-modulofus-design.md`, étapes 2 et 3.

## Décisions prises pour ce plan

- **Lecture à l'écran : hors de ce plan.** Elle a besoin des captures d'HDV de l'utilisateur. La saisie à la main passe par le même journal (`source`).
- **Catalogue compact fourni avec l'appli** (`crates/core/data/catalogue.json`, fait par `tools/catalogue.py`) au lieu d'un téléchargement de 100 Mo au premier lancement. Il change avec les versions de ModuloFus.
- **Journal de prix en texte** (`prix.jsonl`, une ligne par lecture) au lieu de SQLite : lisible, facile à sauvegarder, suffisant pour un joueur.

## Contraintes

- Prix en kamas entiers. Taxe en centièmes de pour cent (`200` = 2 %).
- Sans prix complet : « incomplet », jamais de décision. Prix moyen : « estimé ».
- L'XP est marquée « estimée » tant que la formule n'est pas confirmée en jeu.

## Tâches

1. **`catalog.rs`** : `Catalog::embedded()`, `item`, `recipe`, `search(texte, craftables seulement, limite)` sans tenir compte des accents.
2. **`prices.rs`** : `Journal::open/record/offers/average/history`, ligne abîmée ignorée, « aucune offre » efface le lot.
3. **`cost.rs`** : `buy`, `Calculator::cost`, `Calculator::plan` (liste de courses avec stock).
4. **`jobs.rs`** : `craft_xp`, `level_xp`, `level_up`.
5. **`workshop.rs`** : fiche, classement, courses, métier, préférences.
6. **Commandes et interface** : modules Prix & craft et Métiers.
