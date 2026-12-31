# AI Kart, version native pour PC

Le jeu complet en un seul fichier, `aikart.exe`, sans connexion ni installation. Tout est calculé :
circuits, véhicules, arbres, textures, ciel et sons ; aucun fichier d'images ou de musique à fournir.

## Jouer

Double-cliquer sur `aikart.exe`. Le premier écran prépare les images (une douzaine de secondes), puis le menu s'ouvre.

| Action | Clavier | Manette |
|---|---|---|
| Accélérer, freiner | Z / S ou flèches | gâchettes |
| Tourner | Q / D ou flèches | stick gauche |
| Déraper (puis turbo) | Maj | LB ou RB |
| Utiliser l'objet | Espace | X |
| Pause | Échap ou P | Start |
| Couper le son | M | |
| Reculer la caméra | molette | |

La progression (records, fantômes, couleurs, championnat) est gardée dans `%APPDATA%\AI Kart\profil.ron`.

## Machine conseillée

Windows 10 ou 11, 64 bits, carte graphique Vulkan ou DirectX 12 récente. Réglé pour 1920 × 1080 à 30 images
par seconde sur une GeForce RTX 4050 portable.

## Construire

```powershell
cargo build --release
```

L'exécutable est écrit dans `target/release`. Le moteur est Bevy 0.20 (Rust) ; la simulation, sans dépendance au
moteur, est dans `sim` et se teste seule avec `cargo test --release` depuis ce dossier.

## Outils de mise au point

- `aikart.exe --capture dossier --name vue --level 4 --at 12` : image d'une course après 12 s, avec le temps de chaque passe.
- `aikart.exe --capture dossier --level 4 --at 12 --pace 6` : cadence réelle, mesurée à l'horloge pendant 6 s de course. Les autres captures avancent à pas fixe : leur durée d'image ne dit rien de la fluidité.
  Autres options : `--weather Pluie`, `--night`, `--sun degrés`, `--kart n`, `--distance m`, `--eye x,y,z,tx,ty,tz`,
  `--ui menu|course|pause|resultats`, `--trial`, `--battle`, `--power`, `--off taa,ssr,plants…`.
- `aikart.exe --capture dossier --ui parcours` : utilise tous les boutons du menu, à la recherche d'un plantage.
- `aikart.exe --son essai.wav` : quelques secondes du mixage des sons.
