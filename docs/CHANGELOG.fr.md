# Historique des versions

Ce qui change pour ceux qui utilisent oedess, version par version. [In English](../CHANGELOG.md).

Les dates sont celles du travail. Ce qui peut être téléchargé se trouve sur la [page des versions](https://github.com/PandeoF1/oedess/releases).

## 0.8.0 - 2026-12-31

### Ajouté

- **Minuteur** : depuis le centre de contrôle ou le lanceur (`minuteur 10`, `minuteur 1h30`). Le temps restant s'affiche dans la pastille de la musique, à côté du titre, et dans son panneau, qui permet de le mettre en pause, d'ajouter une minute ou de l'arrêter. Sans cette pastille, il est à côté du dock. Il survit à un redémarrage d'oedess.
- **Bluetooth** : un panneau avec les appareils déjà associés et leur batterie. Un clic connecte ou déconnecte un casque ou une enceinte. Il s'ouvre depuis le centre de contrôle.
- **Lanceur** : il trouve aussi les fichiers, par l'index de Windows, et propose de chercher sur le web. Tout, Applis, Fichiers, Actions et Web trient les réponses, et Tab écrit la fin du nom. Le moteur de recherche se choisit ; rien ne lui est envoyé avant que vous le demandiez.
- **Centre de contrôle** : ses boutons ronds se choisissent et se rangent, avec le crayon. Nouveaux : ne pas déranger, enregistrer l'écran, minuteur, verrouiller, réglages, gestionnaire des tâches, neige.
- **Appels** : tant qu'un programme comme Discord utilise le micro et joue du son, une carte à côté du dock dit depuis combien de temps. Elle coupe le micro, règle le volume de l'appel et y ramène. C'est Windows qui coupe : le programme lui-même ne l'affiche pas. Se désactive dans Réglages, Notifications.
- **Pastilles**, une apparence pour les icônes du dock : chacune dans une goutte de verre.
- Les boutons ronds du centre de contrôle peuvent être creusés, dans Réglages, Verre.
- Un téléphone en charge le montre : un éclair vert dans la barre et dans son panneau.

### Corrigé

- La pochette de ce qui joue est redemandée quand elle n'est pas arrivée, au lieu de rester vide jusqu'au morceau suivant.
- Autres lecteurs : leur bouton lecture et pause fonctionne. Il échangeait les lecteurs à la place.
- Un jeu en plein écran récupère la mémoire des widgets qu'il cache : 30 Mo sur un écran de 2560 × 1440.
- **Les icônes en verre clair ou teinté** sont mieux dessinées : les photos et les dessins le restent, en nuances de gris, au lieu de tourner à la photocopie, et les autres ont plus de contraste.
- Les barres qui suivent le son bougent de nouveau avec notre musique pendant qu'un autre programme s'entend, et à faible volume.
- Le titre dans la pastille de la musique n'est plus coupé quand la barre est haute.

## 0.7.0 - 2026-12-30

### Ajouté

- Une page pour les widgets dans les réglages : chacun y a son aperçu, son fond (verre, couleur ou aucun), sa couleur et son accent. Un clic droit sur un widget y mène.
- **Pterodactyl**, dans Réglages, Extensions : vos serveurs dans une fenêtre de verre, qui se trouve dans le lanceur et s'épingle au dock comme un programme. Console en direct, démarrer, redémarrer, arrêter et tuer, processeur, mémoire, réseau et disque, et les fichiers, avec un éditeur. La liste se range à la main, et en groupes qui se replient. Il lui faut l'adresse du panel et une clé client, que Windows chiffre sur le PC.
- Le lanceur trouve les pages des réglages et nos propres fenêtres sous d'autres noms, en français et en anglais (« parametres », « settings », « reglages dock », « serveurs »), et pardonne une faute de frappe.
- Les pages des réglages défilent quand elles dépassent de la fenêtre.
- **Du verre pour Discord**, dans Réglages, Extensions. Il demande Vencord, un projet à part. Discord interdit les applis modifiées : oedess le dit avant de changer quoi que ce soit.
- **Du verre pour Steam**, dans Réglages, Extensions : Steam laisse voir ce qu'il a derrière lui, à vos couleurs. Il demande SteamInRust, un client Steam à part qui n'est pas fait par Valve : oedess le dit avant de changer quoi que ce soit.
- Musique : le bord de la bibliothèque se tire, jusqu'aux pochettes seules ou jusqu'à disparaître. Un bouton et Ctrl+B la masquent.

### Modifié

- La météo et le soleil ont le même verre que les autres widgets. La couleur du ciel devient un choix.

### Corrigé

- Une de nos fenêtres qui passait devant montrait un moment, jusqu'à une seconde, ce qu'elle avait derrière elle avant. Elle est maintenant dessinée avant d'y aller.
- En français, le lanceur montrait les noms de nos fenêtres en anglais.
- Une application glissée au-delà du séparateur du dock en sort quand elle n'est pas ouverte, au lieu de revenir.

## 0.6.1 - 2026-12-30

### Corrigé

- Dans la liste d'Alt+Tab, la vitre de nos fenêtres montrait ce qu'il y avait derrière elles. Elle y montre le fond d'écran.
- Les fonds d'écran animés, comme ceux de Wallpaper Engine, pouvaient rester figés : la fenêtre de nos widgets couvrait tout l'écran, comme un jeu.
- Le verre suit un fond d'écran animé au lieu de montrer celui de Windows.
- Les températures étaient trop loin de leur niveau dans la barre.
- Le téléphone de la barre ressemble à un téléphone.

## 0.6.0 - 2026-12-29

Votre Spotify, en verre.

### Nouveau

- **Les fichiers sur chaque écran.** Ceux que Windows avait sur un autre écran y restent, et les icônes se déplacent d'un écran à l'autre.
- Une appli se glisse du lanceur vers le dock.
- **Musique** : votre compte Spotify dans une fenêtre de verre, pour Spotify Premium. Accueil, recherche, titres likés, playlists, albums et artistes, file d'attente, appareils, vue plein cadre, j'aime, playlists à remplir et à créer, minuterie. Tapez `musique` dans le lanceur.
- **La lumière de la fenêtre vient de la pochette** en cours. Neuf styles, ou le vôtre : lumière, accent, verre, disposition, taille des pochettes, ordre de l'accueil.
- **Le style Œdess suit les réglages** : couleur d'accent, verre, clair ou sombre, comme le terminal et les dossiers, et tout de suite.
- **La musique continue fenêtre fermée**, et rend la mémoire dont la fenêtre avait besoin. Les touches du clavier, l'écran verrouillé et la barre la commandent.
- **Connectez-vous, et ça joue** : le son vient du lecteur web de Spotify, qui reste caché et n'est là que quand il y a quelque chose à jouer. Soloist, un lecteur bien plus léger, reste proposé à qui veut bien lui chercher une clé.
- Playlists, albums et artistes se rangent à la main, dans la liste de côté. La bibliothèque, les listes et les pochettes sont là tout de suite la fois suivante.
- Le volume est aussi précis en bas qu'en haut, pour la musique de fond.
- Un titre laisse la place au suivant : pochette, nom, lumière et boutons changent ensemble.
- Les emojis ont leurs couleurs, partout dans Œdess.
- L’aléatoire a sa couleur sur la page d’une liste aussi, et il est retenu jusqu’à ce que le lecteur soit là.

### Mieux

- Une fenêtre que l'on glisse avance à chaque image, et la lumière dans sa vitre ne tremble plus.
- Musique : continuer ou non une fois la fenêtre fermée est la première ligne de la page Apparence. Le lecteur caché pèse un peu moins.
- La vitre de la musique, du terminal et des dossiers ne clignote plus quand une fenêtre arrive ou part derrière elle, ni quand on la glisse au-dessus des autres.
- Nos applis portent leur nom, sans Œdess devant : Fichiers, Musique et Réglages.

### Corrigé

- Une icône déplacée dans le dock pouvait revenir à sa place, jusqu'au prochain changement de fenêtre. Épingler pouvait prendre le même retard.
- Les fichiers du bureau étaient tous ramenés sur l'écran principal.
- Une souris dont la batterie n'est pas encore connue avait dans la barre l'icône de son programme, au lieu de la nôtre.
- Le processus du terminal et des fichiers pouvait planter à la fermeture de sa dernière fenêtre. Rien ne se voyait, mais Windows gardait un rapport à chaque fois.

## 0.5.1 - 2026-12-28

Un plantage de moins.

### Corrigé

- Œdess pouvait planter quand la sortie son changeait : au démarrage de Windows, ou en branchant un casque.
- Le chapeau d'un bonhomme de neige cassé était un carré noir.
- L'icône du programme était encore l'ancienne.

## 0.5.0 - 2026-12-28

Il demande avant de partir, se met à jour tout seul, et fait la même chose pour moins cher.

### Nouveau

- **Éteindre se demande sur tout l'écran**, comme redémarrer et se déconnecter, avec les applications encore ouvertes. `Entrée` confirme, `Échap` ou un clic ailleurs ramène au travail. Dans les réglages, Général : un compte à rebours, le second clic dans le menu comme avant, ou aucune question.
- **Le lanceur agit** : taper `éteindre`, `sombre`, `verrouiller` ou `capture`. Il fait les calculs, `12,5 * 8 + 20 %`, et `Entrée` copie le résultat.
- Le lanceur a, à son pied, les réglages, la veille, le redémarrage et l'arrêt.
- **Mises à jour** : une fois par jour, oedess demande à GitHub s'il y a une nouvelle version, la télécharge, la vérifie, et la met en place quand personne n'utilise le PC. Les terminaux et les dossiers restent ouverts. Dans les réglages, il peut seulement prévenir, ou ne jamais demander.
- Il y a l'hiver, quelque part dans les réglages.
- **La barre en îlots, avec n'importe quel style** : juste sous les styles dans les réglages, ou d'un clic droit sur la barre. L'aspect des icônes s'y choisit aussi.

### Mieux

- **Le dock n'est redessiné que quand quelque chose y change.** Il l'était à chaque changement de titre de n'importe quelle fenêtre, et en continu quand quelque chose bougeait ailleurs alors que le pointeur était posé dessus. Sur la même machine, sans carte graphique, déplacer une fenêtre pendant deux secondes prenait 1,3 à 3,6 secondes de processeur, et en prend 0,02.
- Le verre en direct ne refait le flou que de ce qui a changé derrière lui.
- Quand quelque chose empêche de copier l'écran, le dock, la barre et les panneaux regardent une par une les fenêtres derrière eux, comme le font nos fenêtres. Ils restaient avec le flou de Windows, qu'aucun réglage ne change.

### Corrigé

- Une modification à la main du fichier de réglages pouvait passer inaperçue pendant que quelque chose bougeait à l'écran, ou tout remettre par défaut jusqu'à la suivante.
- Le verre en direct pouvait s'arrêter pour de bon après quelques verrouillages ou changements d'écran.
- En thème clair, les icônes d'aspect Verre étaient dessinées en négatif.
- Un film qui remplit un autre écran sans être au premier plan y fait partir la barre et le dock, lui aussi.

## 0.4.0 - 2026-12-28

Les notifications en verre.

### Nouveau

- **Notifications** : des bulles en verre sous la barre, à la place de celles de Windows. Un clic ouvre le programme, la croix l'efface. Elles se taisent en jeu, et quand Windows est sur Ne pas déranger.
- Une cloche dans la barre liste celles qui attendent. Elle n'est là que s'il y en a.
- Les appels, alarmes et rappels qui attendent une réponse montrent toujours la bulle de Windows, avec ses boutons, après quelques secondes.
- Réglages, Notifications : retrouver celles de Windows, ou avoir les nôtres aussi pendant les jeux.

## 0.3.4 - 2026-12-27

Le verre revient tout de suite après une capture.

### Mieux

- Le centre de contrôle reflète la souris, déformée et colorée par le bord de son verre. Dans les réglages, Verre : partout, ou pas du tout.

### Corrigé

- Le lanceur et les panneaux étaient gris quand on les ouvrait dans les quatre secondes après une capture d'écran.
- Avec le thème de verre, Firefox reste transparent derrière les autres fenêtres. Windows le remplaçait par un gris uni.
- Dans Firefox avec les onglets verticaux, le haut de la fenêtre ne coupe plus les coins de la barre d'adresse.

## 0.3.3 - 2026-12-27

Firefox en verre.

### Nouveau

- **Un thème de verre pour Firefox** : onglets, barre d'adresse, menus et nouvel onglet, dans l'esprit d'Îlots. Un bouton dans Réglages, Extensions le met, et le retire. Ce qu'il ne sait pas faire est dans [ses notes](https://github.com/PandeoF1/oedess/blob/main/extras/firefox/README.md), en anglais.

## 0.3.2 - 2026-12-27

Alt+Tab là où on le cherche, et une nouvelle tête pour le terminal.

### Mieux

- Alt+Tab s'affiche toujours sur l'écran principal. Dans les réglages, Général : plutôt là où est la souris.
- Le terminal s'appelle simplement Terminal, et a une nouvelle icône aux couleurs du logo.

### Corrigé

- La courbe du widget réseau était en escalier. Elle est lisse maintenant.
- Lecture et pause laissent chaque musique à sa place. Elles l'échangeaient avec l'autre.

## 0.3.1 - 2026-12-27

Des boutons qui marchent aussi à côté d'un jeu.

### Mieux

- Capture, choix d'écran, réglages rapides de Windows, notifications et affichage du bureau ne dépendent plus de la touche Windows, que certains jeux bloquent.
- La pastille de musique est aussi haute que les autres dans la barre d'Îlots et d'Aurore.

## 0.3.0 - 2026-12-27

Des panneaux plus légers, la musique dans ses propres couleurs, et votre calendrier du travail tout seul.

### Nouveau

- **Centre de contrôle** en morceaux de verre séparés, avec la musique en cours dans un coin.
- **Mémoire** sur le bureau, en liquide qui monte quand elle se remplit. À choisir dans Réglages, Bureau.
- **Sélectionner sur le bureau** étire une feuille de verre liquide, même sans aucune icône, sur tous les écrans.
- **La musique s'ouvre depuis sa pastille** en haut de l'écran, dès que la souris s'y pose. Noire, en verre ou sur sa pochette, dans la barre et une fois ouverte : à choisir dans Réglages, Musique.
- **Le verre, endroit par endroit** : dock, barre, panneaux, fenêtres, musique et bureau suivent le reste ou ont leur propre réglage. En plus : bord, éclat, couleurs, couleur de la teinte, types tout faits, et arrondi des coins.
- **Outlook et Teams dans le calendrier** : connexion à Microsoft depuis les réglages, dans votre navigateur. Les réunions sont relues toutes les 15 minutes, et un clic rejoint celle de Teams.

### Mieux

- La musique en cours s'écrit sur sa pochette, floutée : dans le centre de contrôle, dans son panneau et sur le bureau.
- Le verre est plus clair et déforme davantage par défaut : moins de gris sur les fenêtres sombres, et la lumière se pose dans les coins.
- Une fenêtre d'Œdess déplacée vite ne prend plus d'un coup les couleurs du fond d'écran.
- Les widgets se voient à travers le verre posé au-dessus.
- La touche Windows ouvre le lanceur même quand un jeu ouvert la bloque.
- Le lanceur ne montre plus le titre Favoris quand il n'y en a pas.
- La pastille de musique ne montre plus le fond d'écran quand une fenêtre agrandie rend la barre unie, et le verre d'Îlots est plus clair.
- La charge d'une souris s'affiche toujours de la même façon, quelle que soit l'image de son programme.

## 0.2.0 - 2026-12-27

Un bureau à soi, des fenêtres en verre, et un verre qui déforme vraiment ce qui se trouve derrière.

### Nouveau

- **Terminal et fichiers en verre**, avec des onglets. PowerShell, invite de commandes, Git Bash et WSL d'un côté ; liste ou grille, aperçus, recherche et glisser-déposer de l'autre.
- **Alt+Tab** avec l'image en direct des fenêtres, dans l'ordre de leur dernière utilisation. Une croix sur chaque carte, ou `Suppr`, ferme une fenêtre.
- **Un bureau où l'on peut travailler** : fichiers et widgets où l'on veut, sélection au rectangle, renommage sur place. Météo, musique, horloges du monde, réseau, disques et d'autres.
- **Gestionnaire des tâches** en verre.
- **Deux styles** : `cristal`, un verre clair aux bords épais, et `aurore`, irisé, avec une lumière qui suit la souris.
- **Musique** dans la barre des menus. Quand plusieurs lecteurs tournent, un clic les échange, et la barre d'espace lance ou met en pause.
- **Carte graphique, manettes et températures** dans la barre des menus. Avec un processeur Intel et le pilote PawnIO, oedess lit lui-même la température du processeur.
- **Favoris et applications récentes** sur la première page du lanceur. Une étoile sur chaque application l’y garde, et dès qu’on écrit il ne reste que les résultats.
- **Téléphone** dans la barre des menus tant qu’il est branché : sa batterie, sa place libre, ses fichiers et ses photos.
- **Calendrier** : les jours s'ouvrent dans Google Agenda, et une adresse iCal privée amène les événements dans le panneau.
- **Garder au premier plan** d'un clic droit sur n'importe quelle barre de titre.
- **Éteindre des écrans**, en noir ou en les retirant du bureau.
- **Barres de titre fusionnées**, désactivées par défaut : une fenêtre agrandie prête la sienne à la barre des menus. Tirer la barre vers le bas rend sa taille à la fenêtre.
- **Instances Minecraft** de Prism Launcher dans le lanceur et le dock.

### Mieux

- Le verre en direct suit les fenêtres, les vidéos et les jeux, et se repose dès que rien ne bouge derrière lui.
- Réfraction, flou, teinte et dispersion vont de rien au double de ce que demande un style, et s'appliquent partout.
- La touche Windows ouvre le lanceur, même par-dessus un jeu en plein écran.
- Le dock s'efface quand une fenêtre a besoin de sa place, et revient au bord de l'écran.
- Tout se déplace ou se cache dans la barre des menus, et les icônes des applications y ont leur place.

### Corrigé

- Un terminal ou un dossier montre le gestionnaire des tâches et les réglages derrière lui, et ceux-ci apparaissent dans les partages d'écran.
- Les panneaux ne s'ouvrent plus en noir, et le verre en direct survit à l'écran de verrouillage.
- La barre des tâches de Windows ne clignote plus quand on change de style.
- L'Explorateur peut redémarrer pendant qu'oedess tourne sans planter en boucle.
- Les applications qui rangent chaque version dans son dossier, comme Discord, n'ont plus qu'une icône.

## 0.1.0 - 2026-12-26

La première version qui tient debout.

### Nouveau

- **Dock** : agrandissement continu, épinglage, fenêtres ouvertes et corbeille, sur trois bords au choix.
- **Barre des menus** avec les vrais menus de l'application active, quand elle en a.
- **Lanceur** de tout ce qui est installé, filtré pendant la frappe.
- **Panneaux** : centre de contrôle, calendrier, réseau, batterie, processeur, mémoire, volume.
- **Trois styles** : `onde`, `cupertino` et `ilots`.
- **Plusieurs écrans** et ultra-large, chacun avec sa barre, son dock et son échelle.
- **Réglages** dans une fenêtre ou dans un fichier, en français et en anglais.
- **Accessibilité** : un nom et un rôle pour chaque élément, le clavier partout, animations réduites et contraste élevé suivis depuis Windows.
- **Installeur** sans droits d'administrateur, et archive portable.
