<p align="center"><img src="assets/logo.png" width="128" alt=""></p>

# oedess

Un dock et une barre de menus en verre liquide pour Windows 11. Un seul exécutable en Rust, sans WebView, sans WinUI,
sans service en arrière-plan.

![Le bureau en style Onde](docs/onde.jpg)

![Écran 21:9 avec le lanceur et les widgets](docs/ultrawide.jpg)

| Cupertino | Îlots |
| --- | --- |
| ![Style Cupertino avec le menu Édition ouvert](docs/cupertino.jpg) | ![Style Îlots avec le panneau mémoire](docs/ilots.jpg) |

| Cristal | Aurore |
| --- | --- |
| ![Style Cristal avec le centre de contrôle](docs/cristal.jpg) | ![Style Aurore avec le panneau du processeur](docs/aurore.jpg) |

<sub>Images produites par `oedess --preview`, avec le même moteur de rendu que l'application.</sub>

## Ce qu'il y a dedans

- **Dock** : agrandissement continu au survol, épinglage, réorganisation à la souris, fenêtres ouvertes, corbeille. En
  bas, à gauche ou à droite. Icônes en tuiles, d'origine, en verre monochrome ou teintées.
- **Barre de menus** : application active et ses menus, mémoire, processeur, carte graphique, leurs températures, manettes, volume, réseau, batterie, clavier, horloge.
  Les éléments se déplacent à la souris et se cachent dans Réglages → Barre des menus.
- **Icônes des applications** dans la barre (Discord, Steam…) : clic, double-clic et clic droit vont à l'application, qui
  ouvre son propre menu. Celles de Windows attendent derrière les flèches. Le choix se fait dans Réglages → Barre des menus.
- **Menus des applications** : les vrais, avec leurs cases cochées et leurs entrées grisées, quand l'application a une
  barre de menus Windows classique. Sinon, les raccourcis habituels (Fichier, Édition, Présentation, Fenêtre).
- **Lanceur** : tous les programmes installés, en grille, filtrés pendant la frappe (`vsc` trouve Visual Studio Code), sur
  l'écran où se trouve la souris.
- **Alt+Tab** en verre, avec l'aperçu en direct de chaque fenêtre. `apps.switcher = false` rend celui de Windows.
- **Terminal** et **fichiers** en verre : onglets, PowerShell, invite de commandes, Git Bash et WSL d'un côté ; liste ou grille avec
  aperçus, recherche, glisser-déposer, corbeille de l'autre. Ils vivent dans un processus à part, qui n'existe que tant qu'une de
  leurs fenêtres est ouverte. Dans le lanceur, avec `Win+E`, ou par `oedess --open terminal` et `oedess --open files`.
  `apps.files = false` rend les dossiers et `Win+E` à l'Explorateur.
- **Premier plan** : clic droit sur la barre de titre de n'importe quelle fenêtre, ou `Ctrl+Alt+T`, pour la garder par-dessus
  les autres. Avec `Maj`, le menu de Windows s'ouvre comme avant ; `apps.title_menu = false` le rend toujours.
- **Éteindre des écrans** : en noir, d'un clic, ou retirés du bureau pour un moment. `Ctrl+Alt+F10` éteint tous les autres, ou
  rallume tout. Il en reste toujours un.
- **Prism Launcher** (Réglages → Extensions) : les instances Minecraft se trouvent dans le lanceur, par nom ou par version, et ont
  leur propre icône dans le dock.
- **Diagnostic** : images par seconde, mémoire, processeur, état du verre et fréquence des écrans, dans une fenêtre qui reste
  ouverte.
- **[Centre de contrôle](docs/control.jpg)** : Wi-Fi, Bluetooth, mode sombre, capture, volume, luminosité, lecture en cours.
- **Agenda** : chaque jour du calendrier s'ouvre dans Google Agenda. Avec l'adresse iCal privée d'un agenda (Google, Outlook,
  iCloud), les événements s'affichent dans le panneau ; ils sont relus toutes les vingt minutes, et l'adresse reste sur le PC.
- **Manettes** : nom, batterie, vibration pour les reconnaître, déconnexion de celles sans fil, accès aux réglages de Windows.
- **Panneaux** : réseau (débits et réseaux à portée), batterie, processeur, mémoire, volume, langue de saisie,
  description du PC.
- **Bureau**, au choix : celui de Windows, le nôtre, ou aucune icône. Sur le nôtre, fichiers et widgets (horloges, météo,
  musique, système, calendrier) se placent où l'on veut sur l'écran principal : sélection au rectangle, renommage sur place,
  dépôt dans un dossier ou vers une autre application, menus en verre. Supprimer passe toujours par la corbeille.
- **Musique** : ce que joue Spotify, un navigateur ou un autre lecteur, et son volume à lui, d'après Windows, donc sans compte
  à relier. Quand plusieurs jouent, les autres restent à portée de clic.
- **Météo** : [open-meteo.com](https://open-meteo.com) reçoit le nom de la ville choisie. Sans ville, rien n'est envoyé.
- **Gestionnaire des tâches** en verre, ouvert depuis les menus. `apps.task_manager = false` rend celui de Windows.
- **Cinq styles** : `cristal` (verre clair aux bords épais, dans l'esprit de macOS 26), `aurore` (irisé, avec une lumière qui suit
  la souris), `onde`, `cupertino` et `ilots` (barres flottantes façon Linux).
- [**Réglages**](docs/settings.jpg) dans une fenêtre, ou dans un fichier TOML appliqué dès l'enregistrement, commentaires conservés.

## Fenêtres agrandies et plein écran

Par défaut (`dock.visibility = "smart"`), le dock s'efface dès qu'une fenêtre a besoin de sa place et revient quand la
souris touche le bord de l'écran. `always` lui garde sa place, `overlay` le laisse par-dessus, `auto-hide` le cache toujours.

En plein écran, barre et dock disparaissent entièrement : rien ne reste par-dessus un jeu, pas même une bande invisible.
La touche Windows les ramène avec le lanceur, et les renvoie. Seule exception, le plein écran *exclusif* de certains jeux,
par-dessus lequel aucun programme ne peut dessiner : choisir « fenêtré sans bordure » dans leurs options.

## Plusieurs écrans et ultra-large

Chaque écran a sa barre, son dock, son verre, son échelle et son propre passage en plein écran : un film sur l'un ne
masque rien sur l'autre. `bar.screens` et `dock.screens` limitent chacun à l'écran principal. Brancher ou débrancher un
écran est pris en compte sans relancer.

Au-delà de 2:1, le menu Fenêtre propose des tiers et une largeur centrée, et `bar.ultrawide = "center"` rassemble la
barre au-dessus du milieu de l'écran plutôt que dans des coins à un mètre l'un de l'autre.

## Installer

Les fichiers sont dans les [versions publiées](https://github.com/PandeoF1/oedess/releases) :

- `oedess-x.y.z-setup.exe` installe pour l'utilisateur courant, sans droits d'administrateur, en français ou en anglais.
  Le relancer met à jour, même si oedess tourne. `/VERYSILENT` pour un déploiement ; `/TASKS=autostart` pour le lancer
  avec Windows.
- `oedess-x.y.z-portable.zip` ne contient que l'exécutable.
- `SHA256SUMS` pour vérifier les deux.

La désinstallation rend la barre des tâches et laisse la configuration dans `%APPDATA%\oedess`.

## Démarrer

Lancer oedess. Le relancer ouvre les réglages. La barre des tâches de Windows est masquée tant qu'oedess tourne et
revient à sa fermeture, même après un plantage : un second processus minuscule ne sert qu'à ça.

```
oedess --quit       quitter
oedess --restore    rendre la barre des tâches, en dernier recours
```

Au clavier : la touche Windows seule ou `Ctrl+Alt+Espace` ouvre le lanceur (`launcher.windows_key = false` rend le menu
Démarrer), `Ctrl+Alt+D` va au dock, `Ctrl+Alt+B` à la barre. Ensuite flèches, `Tab`, `Entrée`, `Maj+F10` pour le menu,
`Échap` pour revenir.

## Le verre

| `glass.mode` | Ce qui est réfracté | Coût |
| --- | --- | --- |
| `live` (par défaut) | Tout. Le fond d'écran est préparé une fois ; les fenêtres et les jeux sont suivis en direct. | Le GPU travaille seulement quand une fenêtre est derrière le verre et que quelque chose y bouge, 60 fois par seconde au plus |
| `hybrid` | Le fond d'écran. Les fenêtres derrière sont floutées par Windows. | Rien au repos |
| `solid` | Rien | Le minimum |

Windows ne donne la température du processeur qu'aux pilotes. Avec un processeur Intel et le pilote [PawnIO](https://pawnio.eu)
(installé par CapFrameX, FanControl et d'autres), oedess la lit lui-même : panneau du processeur ou Réglages → Extensions. Windows
demande l'accord une fois, car il faut des droits d'administrateur. Seul un petit lecteur les reçoit, dans `Program Files`, lancé et
arrêté avec oedess ; le reste garde les droits ordinaires. Sinon, elle vient d'un programme ouvert qui la partage : MSI Afterburner,
HWiNFO (option « Shared Memory Support ») ou Core Temp.

Sans carte graphique, ou en économie d'énergie, `live` se comporte comme `hybrid`.

Pendant qu'il suit une fenêtre, Windows impose d'exclure oedess des captures, sinon il se filmerait lui-même. Il se montre de
nouveau le temps d'une capture avec `Impr. écran` ou `Win+Maj+S`, mais reste absent des vidéos et des partages d'écran.

Tout le reste (réfraction, flou, teinte, tailles, vitesse des animations, modules) est décrit dans
[`config.example.toml`](config.example.toml), à placer dans `%APPDATA%\oedess\config.toml`.

## Consommation

Mesuré par `tools/smoke.ps1` en CI : Windows Server 2025, machines virtuelles EPYC ou Xeon, 1920×1080, dock et barre affichés.

| | Processeur (un cœur) | Mémoire privée |
| --- | --- | --- |
| Au repos, au lancement | 0,13 à 0,18 % | 16 à 17 Mo |
| Au repos, après avoir ouvert tous les panneaux, le lanceur et les réglages | 0,18 à 0,26 % | 19 à 21 Mo |
| Au repos, deux écrans (simulés) | 0,20 à 0,27 % | 15 à 19 Mo |
| Gardien de la barre des tâches | en attente | 1,0 à 1,3 Mo |

Les icônes et la liste des programmes sont lues par un second processus qui disparaît quelques secondes plus tard, avec les
extensions de l'Explorateur que Windows y charge. Ouvrir le lanceur laissait 16 Mo derrière lui sans cette précaution.

Cette machine n'a pas de carte graphique : le processeur y dessine tout. Avec un vrai GPU, le processeur travaille moins,
mais le pilote graphique ajoute sa propre mémoire au processus. La charge GPU n'a pas été mesurée.

Au repos, rien n'est dessiné : la boucle dort jusqu'à la prochaine minute, au prochain relevé ou à un événement Windows.

## Accessibilité

Chaque élément a un nom, un rôle et une action pour le Narrateur et NVDA (UI Automation) ; le test de CI se repère
d'ailleurs uniquement par cet arbre. Navigation complète au clavier, réduction des animations et transparence désactivée
suivies depuis Windows, contraste du texte testé sur fond clair et sombre.

## Limites

- Les applications qui dessinent leurs menus elles-mêmes (navigateurs, Electron, applications du Store) n'en donnent pas
  accès : elles gardent les raccourcis standards.
- Depuis Windows 11 24H2, la liste des réseaux Wi-Fi exige l'accès à la localisation. Le panneau le dit et mène au réglage.
- La luminosité d'un écran externe demande qu'il accepte DDC/CI ; sinon le curseur n'apparaît pas.
- Quand une fenêtre lancée en administrateur a le focus, Windows cache les touches aux autres programmes : la touche
  Windows ouvre alors le menu Démarrer.
- Les notifications restent celles de Windows.
- La température du processeur n'est pas affichée : Windows ne la donne qu'à un pilote.
- L'écran de verrouillage (`Win+L`) reste celui de Windows, qui protège la session : oedess peut seulement lui donner l'image du
  bureau, depuis Réglages → Apparence.
- Un événement noté dans un autre fuseau horaire s'affiche à l'heure de ce fuseau.
- Windows ne sait pas éteindre toutes les manettes Bluetooth. Quand il refuse, ses réglages s'ouvrent.
- Wi-Fi, Bluetooth, luminosité et batterie n'existent pas sur les machines de la CI : ce code a peu rencontré de matériel.
- L'exécutable n'est pas signé : SmartScreen préviendra au premier lancement.

## Développer

```
cargo test --workspace
cargo build --release
pwsh tools/smoke.ps1      # masque la barre des tâches, clique partout, mesure : fermer son travail avant
pwsh tools/smoke.ps1 -Parts tray,windows      # seulement ces parties
```

`crates/core` contient la logique pure (géométrie, ressorts, configuration, couleurs) et se teste sur n'importe quel
système. `crates/shell` contient Windows : fenêtres, Direct3D 11, composition.

Le logo est dessiné dans `assets/logo.svg` ; `node tools/logo.mjs` en refait l'icône.

## Publier

À chaque push, la CI teste et construit, met l'installeur à disposition, puis utilise oedess sur un vrai bureau Windows.
Sur une branche, elle n'y essaie que ce que les changements touchent depuis le dernier passage réussi : `tools/changed.sh`
dit quoi. Tout est essayé sur `main`, pour une version, à la demande, ou si le message de commit contient `[full]` : les
mesures de consommation, puis l'installation, la mise à jour et la désinstallation du paquet.

Pour publier une version, changer `version` dans `Cargo.toml`, puis :

```
git tag v0.1.0 && git push origin v0.1.0
```

Le même parcours est refait, et la version n'est publiée que s'il réussit. L'onglet Actions permet aussi de lancer
`release` à la main : le tag est alors créé tout seul. Un tag qui ne correspond pas à `Cargo.toml` est refusé.
Ne pas taguer un commit marqué `[skip ci]` : GitHub ignorerait aussi le tag.
