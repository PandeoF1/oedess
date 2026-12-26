# oedess

Un dock et une barre de menus en verre liquide pour Windows 11. Un seul exécutable en Rust, sans WebView, sans WinUI,
sans service en arrière-plan.

![Le bureau en style Onde](docs/onde.jpg)

| Cupertino | Îlots |
| --- | --- |
| ![Style Cupertino avec le menu Édition ouvert](docs/cupertino.jpg) | ![Style Îlots avec le panneau mémoire](docs/ilots.jpg) |

<sub>Images produites par `oedess --preview`, avec le même moteur de rendu que l'application.</sub>

## Ce qu'il y a dedans

- **Dock** : agrandissement continu au survol, épinglage, réorganisation à la souris, fenêtres ouvertes, corbeille.
  Icônes en tuiles, d'origine, en verre monochrome ou teintées.
- **Barre de menus** : application active et ses menus, zone de notification, mémoire, processeur, volume, réseau,
  batterie, clavier, horloge. L'ordre et la liste se choisissent dans le fichier de configuration.
- **Panneaux** : processeur (historique, cœurs, processus) et mémoire (historique, processus, barrettes), volume.
- **Trois styles** : `onde` (le sien), `cupertino` (proche de macOS), `ilots` (barres flottantes façon Linux).
- [**Réglages**](docs/settings.jpg) dans une fenêtre, ou dans un fichier TOML appliqué dès l'enregistrement, commentaires conservés.

## Démarrer

Lancer `oedess.exe`. Le relancer ouvre les réglages. La barre des tâches de Windows est masquée tant qu'oedess tourne et
revient à sa fermeture, même après un plantage : un second processus minuscule ne sert qu'à ça.

```
oedess --quit       quitter
oedess --restore    rendre la barre des tâches, en dernier recours
```

Au clavier : `Ctrl+Alt+D` va au dock, `Ctrl+Alt+B` à la barre. Ensuite flèches, `Tab`, `Entrée`, `Maj+F10` pour le menu,
`Échap` pour revenir.

## Le verre

| `glass.mode` | Ce qui est réfracté | Coût |
| --- | --- | --- |
| `hybrid` | Le fond d'écran, une fois. Les fenêtres derrière sont floutées par Windows. | Rien au repos |
| `live` | Tout ce qui se trouve derrière, en direct | Le GPU travaille quand quelque chose bouge dessous |
| `solid` | Rien | Le minimum |

En mode `live`, Windows impose d'exclure oedess des captures d'écran, sinon il se filmerait lui-même.

Tout le reste (réfraction, flou, teinte, tailles, vitesse des animations, modules) est décrit dans
[`config.example.toml`](config.example.toml), à placer dans `%APPDATA%\oedess\config.toml`.

## Consommation

Mesuré par `tools/smoke.ps1` en CI : Windows Server 2025, machines virtuelles EPYC ou Xeon, 1920×1080, dock et barre affichés.

| | Processeur (un cœur) | Mémoire privée |
| --- | --- | --- |
| Au repos, au lancement | 0,18 à 0,23 % | 17 à 19 Mo |
| Au repos, après avoir ouvert panneaux, menus et réglages | 0,19 à 0,26 % | 20 à 23 Mo |
| Mode `live`, bureau immobile | 0,55 à 0,61 % | 21 à 24 Mo |
| Gardien de la barre des tâches | en attente | 1,3 Mo |

Cette machine n'a pas de carte graphique : le processeur y dessine tout. Avec un vrai GPU, le processeur travaille moins,
mais le pilote graphique ajoute sa propre mémoire au processus. La charge GPU n'a pas été mesurée.

Au repos, rien n'est dessiné : la boucle dort jusqu'à la prochaine minute, au prochain relevé ou à un événement Windows.

## Accessibilité

Chaque élément a un nom, un rôle et une action pour le Narrateur et NVDA (UI Automation) ; le test de CI se repère
d'ailleurs uniquement par cet arbre. Navigation complète au clavier, réduction des animations et transparence désactivée
suivies depuis Windows, contraste du texte testé sur fond clair et sombre.

## Limites

- Écran principal seulement, dock en bas seulement.
- Les menus Fichier, Édition, etc. envoient les raccourcis standards à l'application : ils ne lisent pas ses vrais menus.
- La recherche, les réglages rapides et le calendrier ouvrent ceux de Windows.
- Le flou système derrière les fenêtres et le rendu du mode `live` n'ont pas encore été vus sur une machine avec GPU : la
  CI n'en a pas, et ce mode est par nature invisible sur ses captures.
- L'exécutable n'est pas signé : SmartScreen préviendra au premier lancement.

## Développer

```
cargo test --workspace
cargo build --release
pwsh tools/smoke.ps1      # masque la barre des tâches, clique partout, mesure : fermer son travail avant
```

`crates/core` contient la logique pure (géométrie, ressorts, configuration, couleurs) et se teste sur n'importe quel
système. `crates/shell` contient Windows : fenêtres, Direct3D 11, composition.
