# AI Kart

Un jeu de kart en 3D qui tourne dans le navigateur, seul contre sept adversaires, sans rien à installer d'autre que Python pour le lancer.

![Le super buggy à l'approche d'un tunnel, sur le circuit Les hauteurs](captures/hauteurs.jpg)

## Captures

| | |
|---|---|
| ![Bataille dans l'arène](captures/bataille.jpg)<br>**Bataille** : une arène, des objets, trois vies | ![Coucher de soleil](captures/coucher-de-soleil.jpg)<br>**Coucher de soleil** : la voiture de drift |
| ![Col alpin sous la neige](captures/col-alpin.jpg)<br>**Col alpin** : la neige rend la route glissante | ![Dans un tunnel](captures/tunnel.jpg)<br>**Dans un tunnel** : phares allumés |
| ![Présentation des véhicules](captures/vehicules.jpg)<br>**Les véhicules** : à regarder sous tous les angles | ![Menu du jeu](captures/menu.jpg)<br>**Le menu** : mode, véhicule, couleur, circuit |

## Lancer le jeu

Il faut [Python 3](https://www.python.org/downloads/) et une connexion Internet (la bibliothèque 3D et la police sont chargées en ligne).

- **Windows** : double-cliquer sur `Lancer AI Kart.bat`.
- **Autres systèmes** : lancer `python3 tools/serveur-local.py` depuis le dossier du jeu.

Le navigateur s'ouvre tout seul. Ouvrir `index.html` directement ne marche pas : les navigateurs refusent de charger les modules du jeu sans serveur.

## Commandes

| Touche | Action |
|---|---|
| `Z` ou `↑` | Accélérer |
| `S` ou `↓` | Freiner, reculer |
| `Q` `D` ou `←` `→` | Tourner |
| `Maj` | Déraper (relâcher pour le turbo) |
| `Espace` | Utiliser l'objet |
| `Molette` | Zoom de la caméra |
| `M` | Couper ou remettre le son |
| `Échap` ou `P` | Quitter la course |

## Les véhicules

| Véhicule | Caractère |
|---|---|
| **Kart** | Bon partout, sans point faible |
| **Super buggy** | Énormes roues et suspensions très souples : il saute loin et passe dans l'herbe, mais se fait bousculer |
| **Camion** | Lourd : il pousse tout le monde et encaisse les objets, mais glisse sous la pluie |
| **Drift** | Le plus rapide, avec un turbo de dérapage qui charge vite, mais il colle à peine à la route |

Les adversaires roulent eux aussi avec un mélange de ces véhicules.

## Les modes

- **Course** : le premier à finir le dernier tour gagne.
- **Contre-la-montre** : seul en piste, contre le fantôme de son meilleur tour.
- **Élimination** : à chaque tour du premier, le dernier est éliminé.
- **Dérapage** : 90 secondes pour marquer le plus de points en glissant.
- **Bataille** : une arène fermée, des objets et trois vies chacun.
- **Championnat** : huit manches, à gagner une par une.
- **Circuit du jour** : un nouveau circuit chaque jour, le même pour tout le monde.

## Les circuits

Sept circuits fixes, des circuits aléatoires et une « Grande traversée » en un seul tour, entre ville, mer et montagne. La météo change la conduite : la pluie et la neige rendent la route glissante.

## Les objets et les pièces

- **Objets** : boost, flaque d'huile, bouclier, missile, aimant, ressort et nuage de pluie. Plus on est loin derrière, meilleur est l'objet.
- **Pièces** : chacune augmente un peu la vitesse maximale, jusqu'à dix. Prendre d'un coup les cinq pièces d'une rangée déclenche un turbo.

## Technique

JavaScript sans étape de compilation, avec [three.js](https://threejs.org/) 0.160. Les circuits, les décors, les véhicules et les sons sont générés par le code. Le code est dans `src/` ; `.backup-original/` garde la toute première version du jeu.
