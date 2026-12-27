<p align="center"><img src="assets/logo.png" width="112" alt=""></p>
<h1 align="center">Œdess</h1>
<p align="center">Un bureau en verre liquide pour Windows 11 : dock, barre des menus, lanceur, terminal et fichiers.<br>Un seul programme de 2,6 Mo écrit en Rust, sans page web, sans WinUI et sans service en arrière-plan.</p>
<p align="center">
  <a href="https://github.com/PandeoF1/oedess/releases">Télécharger</a> ·
  <a href="docs/CHANGELOG.fr.md">Historique des versions</a> ·
  <a href="config.example.toml">Tous les réglages</a> ·
  <a href="CONTRIBUTING.md">Compiler</a> ·
  <a href="README.md">English</a>
</p>

![Le bureau en style Cristal, avec ses widgets](docs/img/fr/cristal.jpg)

| Terminal | Fichiers |
| --- | --- |
| ![Un terminal en verre avec deux onglets](docs/img/fr/terminal.jpg) | ![Un dossier dans une fenêtre en verre](docs/img/fr/files.jpg) |
| **Lanceur** | **Centre de contrôle** |
| ![Le lanceur et sa grille d’applications](docs/img/fr/launcher.jpg) | ![Le centre de contrôle, ouvert depuis la barre](docs/img/fr/control.jpg) |

<sub>Images dessinées par `oedess --preview`, avec le moteur de rendu de l’application. [Cinq styles](docs/img/fr) : `cristal`, `aurore`, `onde`, `cupertino`, `ilots`.</sub>

## Ce qu’il y a dedans

- **Dock** en bas, à gauche ou à droite : agrandissement continu, épinglage, réorganisation, fenêtres ouvertes, corbeille.
- **Barre des menus** : menus de l’application active, musique, mémoire, processeur, carte graphique, températures, manettes, volume, réseau, batterie et horloge. Tout se déplace à la souris ou se cache. Les icônes des applications y sont aussi.
- **Lanceur** de tous les programmes installés, filtrés pendant la frappe (`vsc` trouve Visual Studio Code).
- **Alt+Tab** avec l’image en direct des fenêtres, dans l’ordre de leur dernière utilisation. La croix d’une carte, ou `Suppr`, ferme la fenêtre.
- **Terminal** : onglets, PowerShell, invite de commandes, Git Bash et WSL.
- **Fichiers** : onglets, liste ou grille, aperçus, recherche, glisser-déposer, corbeille.
- **Bureau** : celui de Windows, le nôtre, ou sans icônes. Sur le nôtre, fichiers et widgets se posent où l’on veut.
- **Panneaux** : centre de contrôle, calendrier, réseau, batterie, processeur, mémoire, carte graphique, manettes, volume, musique.
- **Gestionnaire des tâches** en verre.
- **Premier plan** : clic droit sur n’importe quelle barre de titre, ou `Ctrl+Alt+T`. Avec `Maj`, c’est le menu de Windows qui s’ouvre.
- **Éteindre des écrans** : en noir, ou en les retirant du bureau. `Ctrl+Alt+F10` éteint tous les autres, ou rallume tout.
- **Barres de titre fusionnées**, désactivées par défaut : une fenêtre agrandie prête la sienne à la barre des menus.
- **Prism Launcher** : les instances Minecraft dans le lanceur et le dock.
- **Français et anglais**, dans Réglages → Général.

Ce qui remplace un élément de Windows se désactive dans les réglages.

## Installer

Depuis la [page des versions](https://github.com/PandeoF1/oedess/releases) :

- `oedess-x.y.z-setup.exe` installe pour l’utilisateur courant, sans droits d’administrateur. Le relancer met à jour. `/VERYSILENT` pour un déploiement, `/TASKS=autostart` pour démarrer avec Windows.
- `oedess-x.y.z-portable.zip` ne contient que le programme et un exemple de réglages.
- `SHA256SUMS` vérifie les deux.

Le programme n’est pas signé : SmartScreen prévient au premier lancement. La désinstallation rend la barre des tâches et laisse vos réglages dans `%APPDATA%\oedess`.

## Utiliser

Lancer oedess. Le relancer ouvre les réglages. La barre des tâches de Windows est masquée tant qu’il tourne, et revient quand il s’arrête, même après un plantage.

| Touches | |
| --- | --- |
| `Win` ou `Ctrl+Alt+Espace` | Lanceur |
| `Ctrl+Alt+D`, `Ctrl+Alt+B` | Dock, barre des menus |
| flèches, `Tab`, `Entrée`, `Maj+F10`, `Échap` | Se déplacer, ouvrir, menu, revenir |
| `Win+E` | Fichiers |

```
oedess --open terminal      ouvrir un terminal
oedess --open files         ouvrir les fichiers
oedess --quit               quitter
oedess --restore            rendre la barre des tâches, en dernier recours
```

Les réglages s’appliquent aussitôt. Ils se trouvent aussi dans `%APPDATA%\oedess\config.toml`, appliqué dès l’enregistrement : [`config.example.toml`](config.example.toml) les décrit tous.

## Le verre

| `glass.mode` | Ce qu’il déforme | Coût |
| --- | --- | --- |
| `live` (par défaut) | Tout : le fond d’écran, les fenêtres, les vidéos et les jeux | Le GPU ne travaille que si quelque chose bouge derrière le verre, 60 fois par seconde au plus |
| `hybrid` | Le fond d’écran. Windows floute ce qui est devant | Rien au repos |
| `solid` | Rien | Le minimum |

En économie d’énergie, ou sans carte graphique, `live` se comporte comme `hybrid`.

## Ce qu’il coûte

Mesuré le 27 décembre 2026 par `tools/smoke.ps1`, sur les machines virtuelles de GitHub (Windows Server 2025, 1920×1080) :

| | Processeur (un cœur) | Mémoire privée |
| --- | --- | --- |
| Au repos, au lancement | 0,16 % | 20 Mo |
| Au repos, après avoir tout ouvert | 0,14 à 0,19 % | 18 à 21 Mo |
| Gardien de la barre des tâches | en attente | 1,2 à 1,7 Mo |

Ces machines n’ont pas de carte graphique. Sur un vrai PC, le pilote graphique ajoute sa propre mémoire au processus. Le terminal et les fichiers tournent dans un second processus, qui n’existe que tant qu’une de leurs fenêtres est ouverte.

## Plusieurs écrans, jeux

Chaque écran a sa barre, son dock et son échelle. Un film en plein écran sur l’un ne masque rien sur l’autre. Au-delà de 2:1, `bar.ultrawide = "center"` rassemble la barre au milieu, et le menu Fenêtre propose des tiers.

En plein écran, la barre et le dock disparaissent entièrement. La touche Windows les ramène avec le lanceur, et les renvoie. En plein écran *exclusif*, aucun programme ne peut dessiner par-dessus le jeu : choisir « fenêtré sans bordure » dans ses options.

## Vie privée

Rien n’est envoyé, à deux exceptions près que vous activez vous-même : la météo interroge [open-meteo.com](https://open-meteo.com) sur la ville que vous avez écrite, et le calendrier lit l’adresse iCal privée que vous avez donnée. Ni compte, ni télémétrie.

## Limites

- Les applications qui dessinent leurs propres menus (navigateurs, Electron, Store) ne les partagent pas : elles ont les raccourcis habituels.
- Pendant que le verre suit une fenêtre, Windows impose d’exclure le dock et les panneaux des captures. Ils reviennent pour une capture (`Impr. écran`, `Win+Maj+S`), pas pour les vidéos ni les partages d’écran.
- Quand une fenêtre lancée en administrateur est devant, Windows cache les touches aux autres programmes.
- La température du processeur demande un processeur Intel et le pilote [PawnIO](https://pawnio.eu), ou un programme ouvert qui la partage (MSI Afterburner, HWiNFO, Core Temp). La première solution demande une fois des droits d’administrateur, pour un petit lecteur qui ne fait que cela.
- Depuis Windows 11 24H2, la liste des réseaux Wi-Fi exige l’accès à la localisation. Le panneau le dit.
- La luminosité d’un écran externe exige DDC/CI.
- Les notifications et l’écran de verrouillage restent ceux de Windows.
- Un événement noté dans un autre fuseau horaire s’affiche à l’heure de ce fuseau.

## Accessibilité

Chaque élément a un nom, un rôle et une action pour le Narrateur et NVDA. Le clavier va partout. Animations réduites, transparence désactivée et contraste élevé sont suivis depuis Windows.
