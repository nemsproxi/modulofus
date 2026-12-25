#!/usr/bin/env python3
"""Fabrique ui/src/data/{lieux,almanax,archimonstres,butin,donjons,quetes,recolte}.json à partir des fichiers du jeu.

Usage : python3 -I tools/monde.py VERSION DOSSIER [DOSSIER...]
Fichiers de dofusdude/dofus3-main : fr, npcs, quests, quest_objectives, quest_steps, maps_information, subareas, areas,
monsters, dungeons, spells, spell_levels, items, achievements, MAPPED_ALMANAX. Fichiers de ledouxm/dofus-sqlite : waypointsdata, hintsdata, hintcategoriesdata,
worldmapsdata, monsterminibossesdata, skillsdata, maps.sqlite.

Aucune position n'est inventée : un PNJ sans position dans les fichiers est absent du résultat.
"""
import json
import re
import sqlite3
import sys
from pathlib import Path

version, folders = sys.argv[1], [Path(p) for p in sys.argv[2:]]
target = Path(__file__).resolve().parent.parent / "ui/src/data"


def load(name):
    path = next(f / f"{name}.json" for f in folders if (f / f"{name}.json").exists())
    return json.loads(path.read_text(encoding="utf-8"))


def rows(name, field):
    return [r["data"] for r in load(name)["references"]["RefIds"] if field in (r.get("data") or {})]


french = load("fr")
french = french.get("entries", french)


def text(key):
    value = french.get(str(key)) or ""
    value = re.sub(r"\{\{[^{}]*?::(.*?)\}\}", r"\1", value)
    return re.sub(r"\s+", " ", re.sub(r"<[^>]*>", "", value)).strip()


def write(name, value):
    path = target / f"{name}.json"
    path.write_text(json.dumps(value, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    print(f"{path.name} : {path.stat().st_size // 1024} Ko")


maps = {m["id"]: m for m in rows("maps_information", "posX") if m["id"]}
areas = {a["id"]: a for a in rows("subareas", "nameId")}
worlds = {w["id"]: text(w["nameId"]) for w in rows("worldmapsdata", "nameId")}

kinds = ["PNJ", "Zaap"]
places = set()


def add(kind, name, map_id, level=0):
    place = maps.get(map_id)
    if not name or not place:
        return
    if kind not in kinds:
        kinds.append(kind)
    zone = text(areas.get(place["subAreaId"], {}).get("nameId"))
    # Monde 1 : la carte principale. -1 : l'intérieur d'un bâtiment.
    world = {1: "", -1: "intérieur"}.get(place["worldMap"], worlds.get(place["worldMap"], "autre carte"))
    # Cartes de scènes et de quêtes, hors du monde : leurs coordonnées ne mènent nulle part.
    if world == "Mappemondes" or zone in ("Domaine des dieux", "Ankama"):
        return
    places.add((kinds.index(kind), name, place["posX"], place["posY"], zone, world, level))


npcs = {n["id"]: text(n["nameId"]) for n in rows("npcs", "nameId")}
for quest in rows("quests", "startPosition"):
    for start in quest["startPosition"]["Array"]:
        add("PNJ", npcs.get(start["npcId"]), start["mapId"])
for goal in rows("quest_objectives", "typeId"):
    if goal["typeId"] in (1, 2, 3, 9, 12):
        add("PNJ", npcs.get(goal["parameters"]["parameter0"]), goal["mapId"])
for zaap in rows("waypointsdata", "mapId"):
    if zaap["activated"]:
        add("Zaap", text(areas[zaap["subAreaId"]]["nameId"]), zaap["mapId"])

levels = {d["entranceMapId"]: d["optimalPlayerLevel"] for d in rows("dungeons", "entranceMapId")}
categories = {c["id"]: text(c["nameId"]) for c in rows("hintcategoriesdata", "nameId")}
for hint in rows("hintsdata", "categoryId"):
    kind = categories[hint["categoryId"]]
    add(kind, text(hint["nameId"]), hint["mapId"], levels.get(hint["mapId"], 0) if kind == "Donjons" else 0)

write("lieux", {"version": version, "kinds": kinds, "places": sorted(places)})
for i, kind in enumerate(kinds):
    print(f"  {kind} : {len({p[1] for p in places if p[0] == i})} noms, {sum(p[0] == i for p in places)} positions")

days = [
    [day, a["offering"]["itemId"], a["offering"]["itemName"]["fr"], a["offering"]["quantity"], a["offeringReceiver"],
     re.sub(r"\s+", " ", re.sub(r"\{\{[^{}]*?::(.*?)\}\}", r"\1", a["bonus"]["fr"])).strip(), a.get("rewardKamas") or 0]
    for a in load("MAPPED_ALMANAX") for day in a["days"] or []
]
write("almanax", {"version": version, "days": sorted(days)})
print(f"  {len(days)} jours, du {min(days)[0]} au {max(days)[0]}")

# L'éternelle moisson (quête 439) donne la liste officielle.
steps = set(next(q for q in rows("quests", "stepIds") if q["id"] == 439)["stepIds"]["Array"])
wanted = {g["parameters"]["parameter1"] for g in rows("quest_objectives", "typeId") if g["stepId"] in steps}
monsters = {m["id"]: m for m in rows("monsters", "grades")}
normal = {b["id"]: b["monsterReplacingId"] for b in rows("monsterminibossesdata", "monsterReplacingId")}
found = []
for i in sorted(wanted & normal.keys()):
    m, base = monsters[i], monsters.get(normal[i])
    zones = m["subareas"]["Array"] or (base or {"subareas": {"Array": []}})["subareas"]["Array"]
    grades = [g["level"] for g in m["grades"]["Array"]] if isinstance(m["grades"], dict) else [g["level"] for g in m["grades"]]
    found.append([i, text(m["nameId"]), text(base["nameId"]) if base else "", min(grades), max(grades),
                  sorted({text(areas[z]["nameId"]) for z in zones if z in areas} - {""})])
write("archimonstres", {"version": version, "monsters": sorted(found, key=lambda f: (f[3], f[1]))})
print(f"  {len(found)} archimonstres, {sum(not f[5] for f in found)} sans zone")

# Butin et récolte, pour les objets du catalogue des prix.
catalogue = json.loads((target.parent.parent.parent / "crates/core/data/catalogue.json").read_text(encoding="utf-8"))
known = {i[0]: i[1] for i in catalogue["items"]}
zones, zone_index = [], {}


def zone(i):
    name = text(areas[i]["nameId"]) if i in areas else ""
    if name and name not in zone_index:
        zone_index[name] = len(zones)
        zones.append(name)
    return zone_index.get(name)


def zone_list(ids):
    return sorted({z for z in map(zone, ids) if z is not None})


drops, beasts = {}, {}
for m in monsters.values():
    for d in m["drops"]["Array"]:
        if d["objectId"] not in known or not text(m["nameId"]):
            continue
        # Un taux nul est un grade qui n'existe pas.
        rates = [r for r in d["percentDropsForGrades"]["Array"] or [d["minDropPercentage"], d["maxDropPercentage"]] if r > 0]
        if not rates:
            continue
        low, high = round(min(rates), 3), round(max(rates), 3)
        beasts[m["id"]] = m
        # Un même monstre peut avoir plusieurs lignes pour un objet : la meilleure est gardée, sans condition d'abord.
        row = (int(d["hasCriterions"]), -high, low, m["id"])
        lines = drops.setdefault(d["objectId"], {})
        lines[m["id"]] = min(lines.get(m["id"], row), row)
harvest = {}
for a in areas.values():
    for i in a["harvestables"]["Array"]:
        if i in known:
            harvest.setdefault(i, set()).add(a["id"])


def beast(m):
    grades = [g["level"] for g in m["grades"]["Array"]]
    return [text(m["nameId"]), min(grades, default=0), max(grades, default=0), zone_list(m["subareas"]["Array"])]


write("butin", {
    "version": version,
    "monsters": {i: beast(m) for i, m in sorted(beasts.items())},
    # objet, nom, [monstre, taux mini, taux maxi, sous condition], zones de récolte
    "items": [
        [i, known[i], [[m, low, -high, cond] for cond, high, low, m in sorted(drops.get(i, {}).values())], zone_list(harvest.get(i, ()))]
        for i in sorted(drops.keys() | harvest.keys())
    ],
    "zones": zones,
})
print(f"  {len(drops)} objets sur des monstres, {len(harvest)} à récolter, {len(beasts)} monstres")


# --- Donjons ---

quest_of = {i: q for q in rows("quests", "stepIds") for i in q["stepIds"]["Array"]}


def linked(d, bosses):
    """Quêtes dont une étape se passe dans ce donjon ou demande son boss."""
    places, found = set(d["mapIds"]["Array"]), {}
    for o in rows_goals:
        if o["mapId"] in places or o["typeId"] in (6, 14, 16) and o["parameters"]["parameter0"] in bosses:
            q = quest_of.get(o["stepId"])
            name = text(q["nameId"]) if q else ""
            if name and not name.startswith("[") and not q["isEvent"]:
                found[q["id"]] = name
    return sorted(([i, n] for i, n in found.items()), key=lambda q: q[1])


rows_goals = rows("quest_objectives", "typeId")


def spot(map_id):
    """x, y et monde d'une carte. Monde vide : on peut y aller avec /travel."""
    place = maps.get(map_id)
    if not place:
        return None
    world = {1: "", -1: ""}.get(place["worldMap"], worlds.get(place["worldMap"], "autre carte"))
    return [place["posX"], place["posY"], world]


def fighter(m):
    """Nom, niveau, vie, PA, PM, résistances (neutre, terre, feu, eau, air) en % et fixes, esquives PA et PM."""
    g = max(m["grades"]["Array"], key=lambda g: g["level"])
    flat = [g[f"reduction{e}Flat"] for e in ("Neutral", "Earth", "Fire", "Water", "Air")]
    percent = [g[f"reduction{e}"] for e in ("Neutral", "Earth", "Fire", "Water", "Air")]
    dodge = [g[k] + g["wisdom"] // 10 for k in ("paLostDodge", "mpLostDodge")]
    return [text(m["nameId"]), g["level"], g["lifePoints"], g["actionPoints"], g["movementPoints"], percent, flat, dodge]


def loot(m):
    """Objets donnés sans condition, avec leur taux au plus haut grade."""
    best = {}
    for d in m["drops"]["Array"]:
        rates = d["percentDropsForGrades"]["Array"] or [d["maxDropPercentage"]]
        if d["objectId"] in known and not d["hasCriterions"] and rates[-1] > 0:
            best[d["objectId"]] = max(best.get(d["objectId"], 0), round(rates[-1], 3))
    return [n for pair in sorted(best.items(), key=lambda p: -p[1]) for n in pair]


spells = {x["id"]: x for x in rows("spells", "spellLevels")}
spell_levels = {x["id"]: x for x in rows("spell_levels", "effects")}
# Effets qui font lancer un autre sort.
CASTS = {792, 793, 1017, 1018, 1160, 2160, 2794, 2960}


def mechanics(m):
    """Textes du jeu sur les sorts et l'état de départ d'un boss. Les sorts sans explication sont laissés de côté."""
    found = list(m["spells"]["Array"])
    start = spell_levels.get(m["grades"]["Array"][-1]["startingSpellId"])
    if start:
        found += [start["spellId"]] + [e["diceNum"] for e in start["effects"]["Array"] if e["actionId"] in CASTS]
    out = []
    for i in dict.fromkeys(found):
        raw = french.get(str(spells.get(i, {}).get("descriptionId"))) or ""
        raw = re.sub(r"<[^>]*>", "", re.sub(r"\{\{[^{}]*?::(.*?)\}\}", r"\1", raw)).strip()
        if len(raw) >= 40 and "#" not in raw and "{" not in raw:
            out.append([text(spells[i]["nameId"]), re.sub(r"\s*\n\s*", "\n", raw)])
    return out


achievements = {a["id"]: a for a in rows("achievements", "descriptionId")}


def win(a):
    """Succès : son nom, et son but avec le nom du challenge plutôt que son numéro."""
    name = text(a["nameId"])
    challenge = name[name.rfind("(") + 1:].rstrip(")") if "(" in name else "demandé"
    return [name, re.sub(r"\[challenge,\d+\]", challenge, text(a["descriptionId"]))]


dungeons, used_monsters, used_items, seen_names = [], {}, set(), set()
for d in sorted(rows("dungeons", "bosses"), key=lambda d: (d["optimalPlayerLevel"], d["id"])):
    name, bosses = text(d["nameId"]), [b for b in d["bosses"]["Array"] if b in monsters]
    if not name or name in seen_names or not bosses:
        continue
    seen_names.add(name)
    rooms = [maps[i] for i in d["mapIds"]["Array"] if i in maps]
    area = areas.get(rooms[0]["subAreaId"], {}) if rooms else {}
    others = [i for i in area.get("monsters", {}).get("Array", []) if i in monsters and i not in bosses and text(monsters[i]["nameId"])]
    for i in bosses + others:
        used_monsters[i] = monsters[i]
    keys = [[o["id"], o["quantity"]] for o in d["requiredObjects"]["Array"]]
    wins = [win(achievements[a]) for a in d["achievements"]["Array"] if a in achievements]
    notes = [n for b in bosses for n in mechanics(monsters[b])]
    dungeons.append([name, d["optimalPlayerLevel"], spot(d["entranceMapId"]), len(rooms), keys, bosses, others, wins, notes, linked(d, bosses)])
beasts = {i: fighter(m) + [loot(m)] for i, m in sorted(used_monsters.items())}
for b in beasts.values():
    used_items |= set(b[8][::2])
used_items |= {k for d in dungeons for k, _ in d[4]}
names = {i["id"]: i["nameId"] for i in rows("items", "nameId")}
write("donjons", {
    "version": version,
    # nom, niveau conseillé, [x, y, monde] de l'entrée, salles, [clé, quantité], boss, autres monstres, succès [nom, but], mécaniques [sort, texte], quêtes [numéro, nom]
    "dungeons": dungeons,
    "monsters": beasts,
    "items": {i: known[i] for i in sorted(used_items) if i in known},
    # Objets d'entrée absents du catalogue des prix : ils s'obtiennent autrement qu'en HDV.
    "others": {i: text(names[i]) for i in sorted(used_items) if i not in known and i in names},
})
print(f"  {len(dungeons)} donjons, {len(beasts)} monstres")

# --- Quêtes ---

objectives = {o["id"]: o for o in rows("quest_objectives", "typeId")}
steps = {s["id"]: s for s in rows("quest_steps", "objectiveIds")}
item_names = {i["ankama_id"]: i["name"]["fr"] for i in load("MAPPED_ITEMS") if i["name"].get("fr")}


def goal_text(o):
    p = [o["parameters"][f"parameter{i}"] for i in range(5)]
    npc, item = npcs.get(p[0]), item_names.get(p[1], "un objet")
    monster = text(monsters[p[0]]["nameId"]) if p[0] in monsters else "un monstre"
    kind = o["typeId"]
    if kind in (0, 4):
        return ("Découvrir : " if kind == 4 else "") + text(p[0])
    if kind == 5:
        return f"Découvrir : {text(areas.get(p[0], {}).get('nameId'))}"
    if kind in (1, 9) and npc:
        return f"Parler à {npc}" if kind == 1 else f"Retourner voir {npc}"
    if kind in (2, 3) and npc:
        return f"{'Montrer' if kind == 2 else 'Apporter'} à {npc} : {max(p[2], 1)} × {item}"
    if kind == 12 and npc:
        soul = text(monsters[p[1]]["nameId"]) if p[1] in monsters else "un monstre"
        return f"Apporter à {npc} : {max(p[2], 1)} × âme de {soul}"
    if kind in (6, 14, 16):
        return f"Vaincre {max(p[1], 1)} × {monster}"
    if kind == 17:
        return f"Fabriquer {max(p[1], 1)} × {item_names.get(p[0], 'un objet')}"
    return ""


def goal_spot(o):
    if o["mapId"] in maps:
        return spot(o["mapId"])
    x, y = o["coords"]["x"], o["coords"]["y"]
    return [x, y, ""] if abs(x) < 200 and abs(y) < 200 and (x, y) != (0, 0) else None


quests = []
for q in rows("quests", "stepIds"):
    name = text(q["nameId"])
    if not name or name.startswith("[") or q["isEvent"]:
        continue
    begin = next(((npcs.get(s["npcId"]) or "", spot(s["mapId"])) for s in q["startPosition"]["Array"] if s["mapId"] in maps), None)
    parts = []
    for i in q["stepIds"]["Array"]:
        if i in steps:
            goals = [[goal_text(objectives[o])] + (goal_spot(objectives[o]) or []) for o in steps[i]["objectiveIds"]["Array"] if o in objectives]
            goals = [g for g in goals if g[0]]
            if goals:
                parts.append([text(steps[i]["nameId"]), goals])
    if begin or parts:
        quests.append([q["id"], name, q["levelMin"], [begin[0], *begin[1]] if begin else 0, parts])
quests.sort(key=lambda q: (q[1].lower(), q[0]))
# numéro, nom, niveau, départ [PNJ, x, y, monde], étapes [nom, [but, x, y, monde]]
write("quetes", {"version": version, "quests": quests})
print(f"  {len(quests)} quêtes")

# --- Récolte ---

# Image posée sur la carte -> ressource. Trouvé en comparant les zones de chaque image à celles que le jeu donne à chaque
# ressource. Les poissons partagent leurs bancs, petits, moyens ou grands : chaque banc est présent dans toutes les zones
# de ses poissons.
SMALL, MEDIUM, LARGE = [1018], [1021], [1839]
LOOKS = {
    "Bois de Frêne": [650], "Bois de Châtaignier": [651], "Bois de Noyer": [652], "Bois de Chêne": [653],
    "Bois d'Érable": [654], "Bois d'If": [655], "Bois de Merisier": [656], "Bois d'Ébène": [657], "Bois de Charme": [658],
    "Bois d'Orme": [659], "Bois de Bombu": [681], "Bois d'Oliviolet": [682], "Bois de Bambou": [685],
    "Bois de Bambou Sombre": [686], "Bois de Bambou Sacré": [1029], "Bois de Kaliptus": [689], "Bois de Tremble": [1289],
    "Bois de Noisetier": [3222], "Bois d'Aquajou": [3551], "Bois de Pin": [7247],
    "Blé": [660], "Houblon": [661], "Lin": [662], "Chanvre": [663], "Orge": [664], "Seigle": [665], "Malt": [667],
    "Avoine": [701], "Riz": [5864, 5865, 5866], "Maïs": [3227, 3228, 3229], "Millet": [3234], "Quisnoa": [3554],
    "Ortie": [3212], "Sauge": [3213], "Trèfle à 5 feuilles": [677], "Menthe Sauvage": [678], "Orchidée Freyesque": [679],
    "Edelweiss": [680], "Graine de Pandouille": [684], "Perce-Neige": [1288], "Belladone": [3223], "Mandragore": [3226],
    "Ginseng": [3230], "Salikrone": [3555],
    "Fer": [1081], "Cuivre": [1075, 2200], "Bronze": [1074, 2188], "Kobalte": [1063, 2205], "Manganèse": [1078, 2206],
    "Étain": [1077, 2203], "Argent": [1072, 2186], "Bauxite": [1073], "Or": [1079, 2208], "Dolomite": [2202],
    "Goujon": SMALL, "Greuvette": SMALL, "Truite": SMALL, "Crabe Sourimi": SMALL, "Poisson-Chaton": SMALL,
    "Poisson Pané": SMALL, "Carpe d'Iem": SMALL,
    "Sardine Brillante": MEDIUM, "Brochet": MEDIUM, "Dorade Grise": MEDIUM, "Perche": MEDIUM, "Raie Bleue": MEDIUM,
    "Lotte": LARGE, "Bar Rikain": LARGE, "Morue": LARGE, "Tanche": LARGE, "Espadon": LARGE, "Poisskaille": LARGE,
    "Kralamoure": [9248], "Anguille": [9255], "Requin Marteau-Faucille": [9256], "Patelle": [3552],
    "Silicate": [2209], "Obsidienne": [1290], "Écume de mer": [3553], "Cendrepierre": [7249, 7250],
}
skills = {s["gatheredRessourceItem"]: s for s in rows("skillsdata", "gatheredRessourceItem") if s["gatheredRessourceItem"] > 0}
job_names = {2: "Bûcheron", 24: "Mineur", 26: "Alchimiste", 28: "Paysan", 36: "Pêcheur"}
by_name = {item_names[i]: i for i in skills if i in item_names}
looks = {}
for name, all_looks in LOOKS.items():
    for look in all_looks:
        looks.setdefault(look, []).append(by_name[name])
shared = {item: look for look, items in looks.items() if len(items) > 1 for item in items}
base = next(f / "maps.sqlite" for f in folders if (f / "maps.sqlite").exists())


# Cartes où un joueur ne va pas récolter : mode tactique, salon, tutoriel, expéditions.
regions = {a["id"]: text(a["nameId"]) for a in rows("areas", "nameId")}


def harvest_zones(item):
    closed = lambda a: regions.get(a["areaId"]) in ("Mode tactique", "Convention", "Expéditions") or text(a["nameId"]) == "Tutoriel guidé"
    return {a["id"] for a in areas.values() if item in a["harvestables"]["Array"] and not closed(a)}


points = {row for row in sqlite3.connect(f"file:{base}?mode=ro", uri=True).execute("select distinct mapId, cellId, gfxId from map_interactions") if row[2] in looks}
areas_of = {i: harvest_zones(i) for i in by_name.values()}
fields, left_out = {}, 0
for map_id, _, look in points:
    place = maps.get(map_id)
    # Le jeu doit confirmer que cette ressource pousse dans cette zone.
    here = [i for i in looks[look] if place and place["subAreaId"] in areas_of[i]]
    if not here or zone(place["subAreaId"]) is None or worlds.get(place["worldMap"]) == "Mappemondes":
        left_out += 1
        continue
    for item in here:
        fields.setdefault(item, {}).setdefault(map_id, 0)
        fields[item][map_id] += 1
field_worlds = ["", "intérieur"]


def world_id(m):
    name = {1: "", -1: "intérieur"}.get(maps[m]["worldMap"], worlds.get(maps[m]["worldMap"], "autre carte"))
    if name not in field_worlds:
        field_worlds.append(name)
    return field_worlds.index(name)


assert left_out < len(points) * 0.08, "trop de points hors des zones officielles : les images ont changé"
write("recolte", {
    "version": version,
    "zones": zones,
    # objet, nom, métier, niveau, puis [zone, x, y, nombre, monde], et le banc partagé ou 0
    "resources": sorted([
        [i, item_names[i], job_names[skills[i]["parentJobId"]], skills[i]["levelMin"],
         sorted([zone(maps[m]["subAreaId"]), maps[m]["posX"], maps[m]["posY"], n, world_id(m)] for m, n in spots.items()), shared.get(i, 0)]
        for i, spots in fields.items()
    ], key=lambda r: (r[2], r[3], r[1])),
    "worlds": field_worlds,
})
print(f"  {len(fields)} ressources, {len(points) - left_out} points, {left_out} écartés")
