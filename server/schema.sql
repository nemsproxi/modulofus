-- Dernier prix vu par chaque joueur, pour un serveur de jeu, un objet et une taille de lot.
CREATE TABLE IF NOT EXISTS prices (
  world INTEGER NOT NULL,
  item INTEGER NOT NULL,
  lot INTEGER NOT NULL,
  sender TEXT NOT NULL,
  price INTEGER NOT NULL,
  -- Heure de réception, donnée par le serveur : c'est elle qui sert de repère aux lectures.
  received INTEGER NOT NULL,
  -- Heure à laquelle le joueur a vu ce prix.
  at INTEGER NOT NULL,
  PRIMARY KEY (world, item, lot, sender)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS recent ON prices (world, received);
