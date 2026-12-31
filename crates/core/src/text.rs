//! Interface strings and number formatting.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Fr,
}

impl Lang {
    /// `setting` is the configured value, `system` the system's language tag.
    pub fn pick(setting: &str, system: &str) -> Self {
        let tag = if setting == "auto" { system } else { setting };
        if tag.to_ascii_lowercase().starts_with("fr") { Self::Fr } else { Self::En }
    }
}

macro_rules! strings {
    ($($id:ident: $en:literal, $fr:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum S { $($id),* }
        impl S {
            pub fn get(self, l: Lang) -> &'static str {
                match (self, l) { $((Self::$id, Lang::En) => $en, (Self::$id, Lang::Fr) => $fr),* }
            }
        }
    };
}

strings! {
    File: "File", "Fichier";
    Edit: "Edit", "Édition";
    View: "View", "Présentation";
    Window: "Window", "Fenêtre";
    New: "New", "Nouveau";
    Open: "Open…", "Ouvrir…";
    Save: "Save", "Enregistrer";
    Print: "Print…", "Imprimer…";
    CloseWindow: "Close Window", "Fermer la fenêtre";
    Undo: "Undo", "Annuler";
    Redo: "Redo", "Rétablir";
    Cut: "Cut", "Couper";
    Copy: "Copy", "Copier";
    Paste: "Paste", "Coller";
    SelectAll: "Select All", "Tout sélectionner";
    Find: "Find…", "Rechercher…";
    ZoomIn: "Zoom In", "Agrandir le contenu";
    ZoomOut: "Zoom Out", "Réduire le contenu";
    ZoomReset: "Actual Size", "Taille réelle";
    FullScreen: "Full Screen", "Plein écran";
    Minimize: "Minimize", "Réduire";
    Maximize: "Zoom", "Agrandir";
    SnapLeft: "Tile Left", "Moitié gauche";
    SnapRight: "Tile Right", "Moitié droite";
    OnTop: "Keep on Top", "Garder au premier plan";
    ShowDesktop: "Show Desktop", "Afficher le bureau";
    Settings: "Settings", "Réglages";
    SettingsMenu: "Settings…", "Réglages…";
    WindowsSettings: "Windows Settings…", "Paramètres Windows…";
    TaskManager: "Task Manager", "Gestionnaire des tâches";
    Lock: "Lock Screen", "Verrouiller l’écran";
    Sleep: "Sleep", "Suspendre l’activité";
    Restart: "Restart…", "Redémarrer…";
    ShutDown: "Shut Down…", "Éteindre…";
    Confirm: "Click again to confirm", "Cliquer encore pour confirmer";
    Quit: "Quit Œdess", "Quitter Œdess";
    Pin: "Keep in Dock", "Garder dans le Dock";
    Unpin: "Remove from Dock", "Retirer du Dock";
    NewWindow: "New Window", "Nouvelle fenêtre";
    ShowInFolder: "Show in Explorer", "Afficher dans l’Explorateur";
    CloseAll: "Close All", "Tout fermer";
    Trash: "Recycle Bin", "Corbeille";
    OpenTrash: "Open", "Ouvrir";
    EmptyTrash: "Empty Recycle Bin…", "Vider la corbeille…";
    Desktop: "Desktop", "Bureau";
    MenuBar: "Menu Bar", "Barre des menus";
    Dock: "Dock", "Dock";
    Launcher: "Launcher", "Lanceur";
    SearchApps: "Search applications", "Rechercher une application";
    Favorites: "Favorites", "Favoris";
    Favorite: "Add to favorites", "Ajouter aux favoris";
    NotFavorite: "Remove from favorites", "Retirer des favoris";
    Recent: "Recent", "Récents";
    RecentApps: "Recent apps in the launcher", "Applications récentes dans le lanceur";
    NoResult: "No application matches", "Aucune application ne correspond";
    SearchFiles: "Search for it on this PC", "Le chercher sur ce PC";
    Loading: "Loading…", "Chargement…";
    Previous: "Previous", "Précédent";
    Next: "Next", "Suivant";
    PlayPause: "Play or pause", "Lecture ou pause";
    ThisPc: "About This PC", "À propos de ce PC";
    Graphics: "Graphics", "Graphismes";
    Screen: "Display", "Écran";
    ScreensLabel: "Displays", "Écrans";
    Storage: "Storage", "Stockage";
    ChooseArea: "Pick an area", "Choisir une zone";
    Displays: "Project to a Display…", "Projeter sur un écran…";
    Uptime: "Running for", "Allumé depuis";
    MoreInfo: "More Info…", "Plus d’infos…";
    FirstThird: "Left Third", "Tiers gauche";
    MiddleThird: "Middle Third", "Tiers central";
    LastThird: "Right Third", "Tiers droit";
    Centered: "Center", "Centrer";
    NextScreen: "Move to Next Display", "Passer sur l’écran suivant";
    Bluetooth: "Bluetooth", "Bluetooth";
    DarkMode: "Dark Mode", "Mode sombre";
    Screenshot: "Screenshot", "Capture";
    Brightness: "Brightness", "Luminosité";
    On: "On", "Activé";
    Off: "Off", "Désactivé";
    Unavailable: "Unavailable", "Indisponible";
    WindowsQuickSettings: "Windows Quick Settings…", "Réglages rapides de Windows…";
    Notifications: "Windows notifications…", "Notifications de Windows…";
    PreviousMonth: "Previous month", "Mois précédent";
    NextMonth: "Next month", "Mois suivant";
    Networks: "Networks", "Réseaux à portée";
    NoNetwork: "No Wi-Fi network in range", "Aucun réseau Wi-Fi à portée";
    WifiDenied: "Windows only lists networks to apps allowed to use location.",
        "Windows ne montre les réseaux qu’aux applications autorisées à utiliser la localisation.";
    LocationSettings: "Location Settings…", "Réglages de localisation…";
    NetworkSettings: "Network Settings…", "Réglages réseau…";
    Connected: "Connected", "Connecté";
    Secured: "Secured", "Protégé";
    Address: "Address", "Adresse";
    Download: "Download", "Réception";
    Upload: "Upload", "Envoi";
    PowerSettings: "Power Settings…", "Réglages d’alimentation…";
    OnBattery: "On battery", "Sur batterie";
    PluggedIn: "Plugged in", "Sur secteur";
    Remaining: "remaining", "restantes";
    BatterySaver: "Battery saver", "Économiseur de batterie";
    LanguageSettings: "Language Settings…", "Réglages de langue…";
    BackMenu: "Back", "Retour";
    ScreenAll: "All", "Tous";
    ScreenPrimary: "Main", "Principal";
    Position: "Position", "Position";
    EdgeBottom: "Bottom", "En bas";
    EdgeLeft: "Left", "À gauche";
    EdgeRight: "Right", "À droite";
    ShowLauncher: "Show the launcher", "Afficher le lanceur";
    Ultrawide: "On very wide displays", "Sur écran très large";
    WideEdges: "In the corners", "Dans les coins";
    WideCenter: "Above the middle", "Au centre";
    AppMenus: "Show applications’ own menus", "Afficher les menus des applications";
    AppIcons: "Applications in the bar", "Applications dans la barre";
    WidgetsLabel: "Desktop", "Bureau";
    ShowWidgets: "Show widgets on the desktop", "Afficher les widgets sur le bureau";
    WidgetClock: "Digital clock", "Numérique";
    WidgetDial: "Analog clock", "À aiguilles";
    WidgetWeather: "Weather", "Météo";
    WidgetMedia: "Music", "Musique";
    DeskIcons: "Desktop icons", "Icônes du bureau";
    DeskWindows: "Windows’ own", "De Windows";
    DeskOwn: "Free", "Libres";
    DeskNone: "None", "Aucune";
    DeskHint: "Free: icons go anywhere on the main display, with a menu made of glass. None: only the widgets, if any.",
        "Libres : les icônes se posent où l’on veut sur l’écran principal, avec un menu en verre. Aucune : seulement les widgets, s’il y en a.";
    HideDeskIcons: "Hide the icons", "Masquer les icônes";
    ShowDeskIcons: "Show the icons", "Afficher les icônes";
    ShowWidgetsMenu: "Show the widgets", "Afficher les widgets";
    RemoveWidget: "Remove this widget", "Retirer ce widget";
    ChooseWidgets: "Choose widgets…", "Choisir les widgets…";
    NewFolder: "New folder", "Nouveau dossier";
    NewFile: "New text file", "Nouveau fichier texte";
    FolderName: "New folder", "Nouveau dossier";
    TextName: "New text", "Nouveau texte";
    Rename: "Rename", "Renommer";
    ToTrash: "Move to Recycle Bin", "Mettre à la corbeille";
    Properties: "Properties", "Propriétés";
    MoreOptions: "Windows menu…", "Menu de Windows…";
    LockPicture: "Use the wallpaper on the lock screen", "Mettre le fond d’écran sur l’écran de verrouillage";
    ChangeWallpaper: "Change the wallpaper…", "Changer le fond d’écran…";
    DisplaySettings: "Display settings…", "Réglages d’affichage…";
    Agenda: "My calendar", "Mon agenda";
    AgendaNone: "Private iCal address", "Adresse iCal privée";
    AgendaHint: "Google Calendar on the web: Settings, the calendar, “Secret address in iCal format”. Copy it, click the field, Ctrl+V. It stays on this PC.",
        "Google Agenda sur le web : Paramètres, l’agenda voulu, « Adresse secrète au format iCal ». La copier, cliquer le champ, Ctrl+V. Elle reste sur ce PC.";
    OpenAgenda: "Open Google Calendar…", "Ouvrir Google Agenda…";
    Outlook: "Outlook and Teams", "Outlook et Teams";
    SignIn: "Sign in to Microsoft", "Se connecter à Microsoft";
    SignOut: "Sign out", "Se déconnecter";
    OutlookHint: "Your meetings in the calendar panel, read-only. The password stays with Microsoft, in your browser.",
        "Vos réunions dans le calendrier, en lecture seule. Le mot de passe reste chez Microsoft, dans votre navigateur.";
    OutlookAsking: "Finish in the browser. If Microsoft asks for the approval of an administrator, yours has to allow Œdess first.",
        "Terminez dans le navigateur. Si Microsoft demande l’accord d’un administrateur, le vôtre doit d’abord autoriser Œdess.";
    OutlookOn: "Signed in. Read again every 15 minutes.", "Connecté. Relu toutes les 15 minutes.";
    OutlookApproval: "Your company does not allow Œdess yet. Ask its administrator to approve it, then sign in again.",
        "Votre entreprise n’autorise pas encore Œdess. Demandez l’accord de son administrateur, puis reconnectez-vous.";
    OutlookAgain: "Microsoft wants you to sign in again", "Microsoft demande de se reconnecter";
    OutlookRefused: "Sign-in not completed. If Microsoft asked for an administrator, yours has to allow Œdess first.",
        "Connexion non terminée. Si Microsoft demandait un administrateur, le vôtre doit d’abord autoriser Œdess.";
    OutlookOffline: "Microsoft does not answer. Œdess will try again.", "Microsoft ne répond pas. Œdess réessaiera.";
    BackToApp: "Back to Œdess: this page can be closed.", "Retour à Œdess : cette page peut être fermée.";
    NewEvent: "New event", "Nouvel événement";
    NoEvent: "Nothing planned", "Rien de prévu";
    AllDay: "all day", "journée";
    AgendaFailed: "This calendar cannot be read", "Cet agenda est illisible";
    PlayerVolume: "Volume of the player", "Volume du lecteur";
    BluetoothSettings: "Bluetooth settings…", "Réglages Bluetooth…";
    PadSettings: "Test and calibrate…", "Tester et calibrer…";
    PadShake: "Make it vibrate", "Faire vibrer";
    PadOff: "Disconnect", "Déconnecter";
    Phone: "Phone", "Téléphone";
    Phones: "Phones", "Téléphones";
    NoPhone: "No phone connected", "Aucun téléphone branché";
    PhoneFiles: "Files", "Fichiers";
    PhonePhotos: "Photos", "Photos";
    PhoneCharging: "Set its USB to “File transfer”", "Régler son USB sur «\u{a0}Transfert de fichiers\u{a0}»";
    PhoneLocked: "Unlock it to see its files", "Le déverrouiller pour voir ses fichiers";
    PhoneLink: "Phone Link…", "Mobile connecté…";
    PhoneSettings: "Mobile devices…", "Appareils mobiles…";
    ToBar: "Show in the bar", "Afficher dans la barre";
    TrayHint: "Drag onto the bar, or click +", "Glisser sur la barre, ou cliquer sur +";
    ResetPlaces: "Tidy up the desktop", "Ranger le bureau";
    City: "City for the weather", "Ville pour la météo";
    CityNone: "None", "Aucune";
    ChooseCity: "Choose a city…", "Choisir une ville…";
    WeatherFailed: "No weather for this city", "Pas de météo pour cette ville";
    SkyClear: "Clear", "Dégagé";
    Highest: "H", "Max.";
    Lowest: "L", "Min.";
    Sunrise: "Sunrise", "Lever";
    Sunset: "Sunset", "Coucher";
    Yesterday: "Yesterday", "Hier";
    Today: "Today", "Aujourd’hui";
    Tomorrow: "Tomorrow", "Demain";
    Disk: "Disk", "Disque";
    Free: "free", "libres";
    ShortProcessor: "CPU", "CPU";
    WidgetWorld: "World clocks", "Monde";
    WidgetSun: "Sun", "Soleil";
    WidgetNetwork: "Network", "Réseau";
    WidgetDisks: "Disks", "Disques";
    WidgetDate: "Date", "Date";
    Cities: "Cities of the world clocks, four at most", "Villes des heures du monde, quatre au plus";
    SkyPartly: "Partly cloudy", "Éclaircies";
    SkyOvercast: "Overcast", "Couvert";
    SkyFog: "Fog", "Brouillard";
    SkyRain: "Rain", "Pluie";
    SkySnow: "Snow", "Neige";
    SkyStorm: "Thunderstorm", "Orage";
    NowPlaying: "Now playing", "En cours de lecture";
    NothingPlaying: "Nothing is playing", "Rien en lecture";
    OpenPlayer: "Open the player", "Ouvrir le lecteur";
    Seek: "Position in the track", "Position dans le morceau";
    WidgetCalendar: "Calendar", "Calendrier";
    WidgetSystem: "System", "Système";
    Search: "Search", "Rechercher";
    ControlCenter: "Control Center", "Centre de contrôle";
    Volume: "Volume", "Volume";
    Mute: "Mute", "Couper le son";
    Muted: "Muted", "Muet";
    SoundSettings: "Sound Settings…", "Réglages du son…";
    Network: "Network", "Réseau";
    Wifi: "Wi-Fi", "Wi-Fi";
    Ethernet: "Ethernet", "Ethernet";
    Offline: "Offline", "Hors ligne";
    Battery: "Battery", "Batterie";
    Charging: "Charging", "En charge";
    InputLanguage: "Input language", "Langue de saisie";
    Language: "Interface language", "Langue de l’interface";
    Clock: "Date and time", "Date et heure";
    HiddenIcons: "Background apps", "Applications en arrière-plan";
    NoIcons: "No background app", "Aucune application en arrière-plan";
    Processor: "Processor", "Processeur";
    Memory: "Memory", "Mémoire";
    Gamepads: "Controllers", "Manettes";
    Gamepad: "Controller", "Manette";
    NoGamepad: "No controller connected", "Aucune manette connectée";
    Wired: "Wired", "Filaire";
    ChargeEmpty: "Battery empty", "Batterie vide";
    ChargeLow: "Battery low", "Batterie faible";
    ChargeMedium: "Battery half full", "Batterie à moitié";
    ChargeFull: "Battery full", "Batterie pleine";
    Temperature: "Temperature", "Température";
    HeatOnce: "Windows will ask for your permission, once.", "Windows demandera votre accord, une seule fois.";
    HeatOwn: "Show the temperature", "Afficher la température";
    OwnHeat: "Read the processor temperature", "Lire la température du processeur";
    OwnHeatHint: "A small reader with administrator rights, in Program Files. It runs only while oedess does. Windows asks before adding or removing it.",
        "Un petit lecteur avec des droits d’administrateur, dans Program Files. Il ne tourne qu’avec oedess. Windows demande avant de l’ajouter ou de le retirer.";
    HeatAdvice: "Windows keeps it to itself: another program must read it.", "Windows ne la donne pas : il faut un programme qui la lise.";
    Launch: "Open", "Ouvrir";
    VideoMemory: "Video memory", "Mémoire vidéo";
    Power: "Power", "Puissance";
    Fan: "Fan", "Ventilateur";
    FanAtRest: "at rest", "à l’arrêt";
    ShowCpuHeat: "Show the processor temperature", "Afficher la température du processeur";
    ShowGpuHeat: "Show the graphics card temperature", "Afficher la température de la carte graphique";
    BarPieces: "In the bar", "Dans la barre";
    DragHint: "Drag anything on the right side of the bar to move it. Drop an application on the arrows to hide it.",
        "Glisser un élément à droite de la barre pour le déplacer. Lâcher une application sur les flèches la masque.";
    PullOut: "Release to remove", "Relâcher pour retirer";
    Processes: "Processes", "Processus";
    EndTask: "End task", "Terminer";
    EndForSure: "End it? Unsaved work is lost", "Terminer ? Le travail non enregistré sera perdu";
    EndRefused: "Windows does not let it be ended.", "Windows refuse de le terminer.";
    WindowsTaskManager: "Open the one of Windows", "Ouvrir celui de Windows";
    OwnTaskManager: "Task manager made of glass", "Gestionnaire des tâches en verre";
    TurnScreens: "Turn Screens Off…", "Éteindre des écrans…";
    Lit: "On", "Allumé";
    StaysOn: "Stays on", "Reste allumé";
    Black: "Black", "Noir";
    Disabled: "Disabled", "Désactivé";
    TurnBlack: "Make it black", "Tout noir";
    TurnOff: "Really disable", "Désactiver vraiment";
    TurnBlackHint: "Windows stay where they are. A click on the black screen lights it again, and so does Ctrl Alt F10.", "Les fenêtres restent en place. Un clic sur l’écran noir le rallume, tout comme Ctrl Alt F10.";
    TurnOffHint: "Its windows move to the other screens. It comes back with Ctrl Alt F10, or when Œdess quits.", "Ses fenêtres vont sur les autres écrans. Il revient avec Ctrl Alt F10, ou quand Œdess quitte.";
    OthersOff: "Turn the others off", "Éteindre les autres";
    AllOn: "Turn everything on", "Tout rallumer";
    Probe: "Œdess, inside", "Œdess, de l’intérieur";
    ProbeMenu: "Diagnostics…", "Diagnostic…";
    Program: "Program", "Programme";
    Drawing: "Drawing", "Dessin";
    Resources: "What it uses", "Ce qu’il utilise";
    CopyAll: "Copy", "Copier";
    OpenLog: "Log", "Journal";
    Switcher: "Open windows", "Fenêtres ouvertes";
    TitleMenu: "Our menu when right-clicking a title bar", "Notre menu au clic droit en haut d’une fenêtre";
    PointerMirror: "Mouse glint", "Reflet souris";
    PointerMirrorHint: "The glass shows the mouse too, bent and coloured by its edge.",
        "Le verre montre aussi la souris, déformée et colorée par son bord.";
    OwnSwitcher: "Alt+Tab made of glass", "Alt+Tab en verre";
    SwitcherScreen: "Alt+Tab shows on", "Alt+Tab s’affiche sur";
    PlacePrimary: "Main display", "Écran principal";
    PlacePointer: "Where the mouse is", "Là où est la souris";
    Name: "Name", "Nom";
    Cores: "Cores", "Cœurs";
    Appearance: "Appearance", "Apparence";
    Glass: "Glass", "Verre";
    General: "General", "Général";
    Plugins: "Extensions", "Extensions";
    Prism: "Prism Launcher", "Prism Launcher";
    PrismHint: "Minecraft instances in the search, by name or by version, and each with its own icon in the dock. Right-click one there to pin it.",
        "Les instances Minecraft dans la recherche, par nom ou par version, et chacune avec sa propre icône dans le dock. Un clic droit dessus dans la recherche l’épingle.";
    Firefox: "Glass theme for Firefox", "Thème de verre pour Firefox";
    FirefoxHint: "Tabs, address bar, menus and new tab page, light or dark as Windows is. One click takes it off.",
        "Onglets, barre d’adresse, menus et nouvel onglet, en clair ou en sombre comme Windows. Un clic le retire.";
    FirefoxOn: "In place. Firefox shows it once restarted.", "En place. Firefox le montre une fois redémarré.";
    FirefoxLeaving: "Taken off. Firefox looks like itself again once restarted.",
        "Retiré. Firefox retrouve son apparence une fois redémarré.";
    FirefoxFailed: "A file of the Firefox profile could not be read or written.",
        "Un fichier du profil de Firefox n’a pas pu être lu ou écrit.";
    Discord: "Glass for Discord", "Verre pour Discord";
    DiscordHint: "The windows behind Discord show through it. Needs Vencord, a separate project that loads themes into it.",
        "Discord laisse voir ce qu’il a derrière lui. Demande Vencord, un projet à part qui y charge des thèmes.";
    DiscordWarning: "Discord forbids modified apps: your account could be suspended. The risk is low, but real. An update of Discord can also break the theme, or keep Discord from starting until Vencord is repaired.",
        "Discord interdit les applis modifiées : votre compte pourrait être suspendu. Le risque est faible, mais réel. Une mise à jour de Discord peut aussi casser le thème, ou l’empêcher de démarrer tant que Vencord n’est pas réparé.";
    DiscordVencord: "Vencord is missing, and its page has just opened. Install it, then apply the theme here.",
        "Il manque Vencord, et sa page vient de s’ouvrir. Installez-le, puis appliquez le thème ici.";
    DiscordRunning: "Quit Discord first, from its icon near the clock, then try again.",
        "Quittez d’abord Discord, par son icône près de l’heure, puis réessayez.";
    DiscordOn: "In place. Discord shows it when it starts.", "En place. Discord le montre à son démarrage.";
    DiscordFailed: "The settings of Vencord could not be read or written. Nothing was changed there.",
        "Les réglages de Vencord n’ont pas pu être lus ou écrits. Ils n’ont pas changé.";
    Steam: "Glass for Steam", "Verre pour Steam";
    SteamHint: "The windows behind Steam show through it. Needs SteamInRust, a separate Steam client.",
        "Steam laisse voir ce qu’il a derrière lui. Demande SteamInRust, un client Steam à part.";
    SteamWarning: "SteamInRust is not made by Valve, nor by us. You sign in to it with your Steam account, at your own risk. The usual Steam stays installed.",
        "SteamInRust n’est fait ni par Valve, ni par nous. Vous y connectez votre compte Steam, à vos risques. Le Steam habituel reste installé.";
    SteamMissing: "SteamInRust is missing, and its page has just opened. Install it, open it once, then apply the theme here.",
        "Il manque SteamInRust, et sa page vient de s’ouvrir. Installez-le, ouvrez-le une fois, puis appliquez le thème ici.";
    SteamChoose: "The theme is ready. In SteamInRust, open Settings, Appearance, and choose Œdess glass.",
        "Le thème est prêt. Dans SteamInRust, ouvrez les réglages, Apparence, et choisissez Œdess glass.";
    SteamRunning: "Quit SteamInRust first, from its icon near the clock, then try again.",
        "Quittez d’abord SteamInRust, par son icône près de l’heure, puis réessayez.";
    SteamOn: "In place. SteamInRust shows it when it starts, and is only see-through while Œdess runs.",
        "En place. SteamInRust le montre à son démarrage. Il faut Œdess ouvert pour voir au travers.";
    SteamFailed: "The theme could not be written. SteamInRust keeps its own.",
        "Le thème n’a pas pu être écrit. SteamInRust garde le sien.";
    ApplyAnyway: "Apply anyway", "Appliquer quand même";
    Apply: "Apply", "Appliquer";
    TakeOff: "Take off", "Retirer";
    PrismMissing: "Prism Launcher is not installed on this PC.", "Prism Launcher n’est pas installé sur ce PC.";
    Theme: "Theme", "Thème";
    Auto: "Auto", "Auto";
    Dark: "Dark", "Sombre";
    Light: "Light", "Clair";
    Accent: "Accent color", "Couleur d’accent";
    Background: "Background", "Arrière-plan";
    Hybrid: "Hybrid", "Hybride";
    Live: "Live", "En direct";
    Solid: "Solid", "Opaque";
    HybridHint: "Refracts the wallpaper once, then costs nothing. Windows behind are blurred by the system.",
        "Réfracte le fond d’écran une seule fois, puis ne coûte rien. Les fenêtres derrière sont floutées par le système.";
    LiveHint: "Refracts windows and games too. Uses the GPU only while they are behind the glass, which screen recordings then leave out.",
        "Réfracte aussi les fenêtres et les jeux. N’utilise le GPU que quand ils sont derrière le verre, alors absent des vidéos d’écran.";
    MotionHint: "Windows is set to show no animations, and Œdess follows. Choose Full to have them here anyway.",
        "Windows est réglé sans animations, et Œdess suit. Choisir Complètes pour les avoir ici quand même.";
    SolidHint: "No transparency: the lightest and the most readable.", "Aucune transparence : le plus léger et le plus lisible.";
    Refraction: "Refraction", "Réfraction";
    Frost: "Blur", "Flou";
    Tint: "Tint", "Teinte";
    Dispersion: "Dispersion", "Dispersion";
    IconSize: "Icon size", "Taille des icônes";
    Magnification: "Magnification", "Agrandissement";
    ZoomOnHover: "Enlarge icons under the pointer", "Agrandir les icônes au survol";
    IslandShut: "In the bar", "Dans la barre";
    IslandOpen: "Once open", "Une fois ouverte";
    IslandCover: "Cover", "Pochette";
    IslandHover: "Open it under the pointer", "L’ouvrir au passage de la souris";
    IslandTitle: "Show the title", "Afficher le titre";
    IslandSound: "Bars that follow the sound", "Barres qui suivent le son";
    IslandOthers: "Show the other players", "Afficher les autres lecteurs";
    MusicHint: "Without the bars, Œdess draws nothing while music plays.", "Sans les barres, Œdess ne redessine rien pendant la musique.";
    MusicAway: "This is for music in the middle of the bar. Drag it there.", "Ces réglages valent pour la musique au milieu de la barre. Glissez-la là.";
    MusicGlass: "Set its glass…", "Régler son verre…";
    Everywhere: "All", "Partout";
    Bar: "Bar", "Barre";
    Panels: "Panels", "Panneaux";
    Windows: "Windows", "Fenêtres";
    Music: "Music", "Musique";
    GlassLook: "Kind", "Type";
    Liquid: "Liquid", "Liquide";
    Follows: "Follow", "Suivre";
    Clear: "Clear", "Limpide";
    Frosted: "Frosted", "Givré";
    Smoked: "Smoked", "Fumé";
    EdgeWidth: "Edge", "Bord";
    Shine: "Shine", "Éclat";
    Vivid: "Colors behind", "Couleurs derrière";
    TintColor: "Tint color", "Couleur de la teinte";
    FollowsHint: "What is not changed here follows All.", "Ce qui n’est pas changé ici suit Partout.";
    WindowsHint: "Settings, tasks, terminals and folders. What is not changed here follows All.",
        "Réglages, tâches, terminaux et dossiers. Ce qui n’est pas changé ici suit Partout.";
    BarGlassHint: "The bar is only made of glass in islands. See Menu bar, Shape.", "La barre n’est en verre qu’en îlots. Voir Barre des menus, Forme.";
    Shape: "Shape", "Forme";
    AsStyle: "As the style", "Selon le style";
    ShapeLine: "Line", "Ligne";
    ShapeIslands: "Islands", "Îlots";
    BarIslands: "Menu Bar in Islands", "Barre des menus en îlots";
    Roundness: "Round corners", "Arrondi des coins";
    MergeTitles: "Merge title bars of maximized windows", "Fondre le titre des fenêtres agrandies";
    BarSolid: "Solid above maximized windows", "Pleine au-dessus d’une fenêtre agrandie";
    Icons: "Icons", "Icônes";
    IconTile: "Tiles", "Tuiles";
    IconNatural: "Original", "D’origine";
    IconMono: "Glass", "Verre";
    IconTinted: "Tinted", "Teintées";
    IconLens: "Pebbles", "Pastilles";
    Hollow: "Hollow buttons", "Boutons creusés";
    Visibility: "Visibility", "Affichage";
    Always: "Always", "Toujours";
    Smart: "Smart", "Intelligent";
    WindowsKey: "Windows key opens the launcher", "La touche Windows ouvre le lanceur";
    Overlay: "Over windows", "Par-dessus";
    AutoHide: "Hidden", "Masqué";
    Labels: "Show labels", "Afficher les noms";
    ShowTrash: "Show Recycle Bin", "Afficher la corbeille";
    ShowDock: "Show the Dock", "Afficher le Dock";
    ShowBar: "Show the menu bar", "Afficher la barre des menus";
    HideTaskbar: "Hide the Windows taskbar", "Masquer la barre des tâches Windows";
    StartWithWindows: "Start with Windows", "Lancer au démarrage";
    Animations: "Animations", "Animations";
    Full: "Full", "Complètes";
    Reduced: "Reduced", "Réduites";
    BarHeight: "Height", "Hauteur";
    OpenConfig: "Open config.toml", "Ouvrir config.toml";
    Notices: "Notifications", "Notifications";
    NoNotices: "Nothing new", "Rien de neuf";
    ClearAll: "Clear all", "Tout effacer";
    Dismiss: "Dismiss", "Effacer";
    JustNow: "now", "à l’instant";
    GlassNotices: "Notifications in glass", "Notifications en verre";
    GlassNoticesHint: "Below the bar, instead of those of Windows. Quiet when Windows is set to Do not disturb.",
        "Sous la barre, à la place de celles de Windows. En silence quand Windows est sur Ne pas déranger.";
    NoticesDenied: "Windows does not let programs read them. See its settings, Privacy, Notifications.",
        "Windows ne laisse pas les programmes les lire. Voir ses paramètres, Confidentialité, Notifications.";
    PlainNoticesHint: "Windows shows them. The bell in the bar still lists them.",
        "Windows les affiche. La cloche de la barre les liste toujours.";
    NoticesInGames: "Also during games", "Aussi pendant les jeux";
    ConfigError: "config.toml could not be read", "config.toml est illisible";
    Close: "Close", "Fermer";
    NewTab: "New tab", "Nouvel onglet";
    OtherShells: "Other shells", "Autres consoles";
    StillBusy: "Something is still running", "Quelque chose tourne encore";
    StillBusyHint: "Closing the terminal stops it.", "Fermer le terminal l’arrêtera.";
    PasteLines: "Paste {} lines?", "Coller {} lignes ?";
    PasteLinesHint: "The shell will run each of them as a command.", "La console exécutera chacune comme une commande.";
    CloseAnyway: "Close anyway", "Fermer quand même";
    Cancel: "Cancel", "Annuler";
    ShellEnded: "The program has ended, code {}. Enter closes the tab.", "Le programme est terminé, code {}. Entrée ferme l’onglet.";
    ShellFailed: "Cannot start {}", "Impossible de lancer {}";
    Computer: "This PC", "Ce PC";
    Folders: "Folders", "Dossiers";
    Disks: "Disks", "Disques";
    Documents: "Documents", "Documents";
    Downloads: "Downloads", "Téléchargements";
    Pictures: "Pictures", "Images";
    MusicFolder: "Music", "Musique";
    Videos: "Videos", "Vidéos";
    PathOf: "Path", "Chemin";
    GoBack: "Back", "Précédent";
    GoForward: "Forward", "Suivant";
    GoUp: "Up", "Dossier parent";
    AsRows: "As a list", "En liste";
    AsPictures: "As pictures", "En vignettes";
    Modified: "Modified", "Modifié";
    SizeOf: "Size", "Taille";
    FreeOf: "{} free of {all}", "{} libres sur {all}";
    EmptyFolder: "Nothing here", "Rien ici";
    NothingFound: "Nothing by that name", "Rien à ce nom";
    CannotOpen: "This folder cannot be opened", "Ce dossier ne s’ouvre pas";
    OpenInTab: "Open in a new tab", "Ouvrir dans un onglet";
    TerminalHere: "Open a terminal here", "Ouvrir un terminal ici";
    MoreChoices: "More choices…", "Plus de choix…";
    ShowHidden: "Show hidden files", "Afficher les fichiers cachés";
    Refresh: "Refresh", "Actualiser";
    OwnTerminal: "Terminal", "Terminal";
    OwnFiles: "Files", "Fichiers";
    OwnMusic: "Music", "Musique";
    Pterodactyl: "Pterodactyl", "Pterodactyl";
    PteroHint: "Your servers: console, start and stop, usage, files. Look for Pterodactyl in the launcher; a right click pins it to the dock.",
        "Vos serveurs : console, marche et arrêt, ressources, fichiers. Cherchez Pterodactyl dans le lanceur ; un clic droit l’épingle au dock.";
    PteroDoor: "The address of your panel, and a client API key, made on its page “API Credentials”.",
        "L’adresse de votre panel, et une clé API client, créée sur sa page « API Credentials ».";
    PteroAddress: "panel.example.com", "panel.exemple.fr";
    PteroKey: "Client API key (ptlc_…)", "Clé API client (ptlc_…)";
    PteroGetKey: "Get a key", "Créer une clé";
    PteroEnter: "Connect", "Se connecter";
    PteroSealed: "Windows encrypts the key on this PC. It only ever goes to this panel.",
        "Windows chiffre la clé sur ce PC. Elle ne part que vers ce panel.";
    PteroAsking: "Asking the panel…", "Connexion au panel…";
    PteroBadAddress: "This is not the address of a panel. It has to be in https, except on your own network.",
        "Ce n’est pas l’adresse d’un panel. Il faut du https, sauf sur votre propre réseau.";
    PteroAdminKey: "This is an administration key (ptla_). Make a client key instead, in your account.",
        "C’est une clé d’administration (ptla_). Créez plutôt une clé client, dans votre compte.";
    PteroNoKey: "The key is missing.", "Il manque la clé.";
    PteroNotKept: "The key could not be saved: it will be asked for next time.",
        "La clé n’a pas pu être enregistrée : elle sera redemandée.";
    PteroSilent: "No answer. Is the address right, and the panel online?",
        "Pas de réponse. L’adresse est-elle bonne, et le panel en ligne ?";
    PteroKeyRefused: "The panel refuses this key.", "Le panel refuse cette clé.";
    PteroSlow: "The panel has been asked too often. Try again in a minute.", "Trop de demandes au panel. Réessayez dans une minute.";
    PteroStrange: "This is not the answer of a Pterodactyl panel.", "Ce n’est pas la réponse d’un panel Pterodactyl.";
    PteroStranger: "The machine of this server refuses the console: type the address of the panel exactly as in the browser.",
        "La machine de ce serveur refuse la console : tapez l’adresse du panel exactement comme dans le navigateur.";
    PteroNone: "No server here", "Aucun serveur ici";
    PteroNewGroup: "New group", "Nouveau groupe";
    PteroUngroup: "Ungroup", "Dégrouper";
    PteroOutOf: "Take out of the group", "Sortir du groupe";
    PteroInto: "Move to “{}”", "Mettre dans « {} »";
    PteroUp: "Move up", "Monter";
    PteroDown: "Move down", "Descendre";
    PteroDropHere: "Drag a server here", "Glissez un serveur ici";
    PteroLeave: "Sign out", "Se déconnecter";
    PteroLeaveAsk: "Sign out of this panel?", "Se déconnecter de ce panel ?";
    PteroLeaveHint: "The key is erased from this PC. It still exists on the panel.",
        "La clé est effacée de ce PC. Elle existe toujours sur le panel.";
    PteroRunning: "Running", "En marche";
    PteroStarting: "Starting", "Démarre";
    PteroStopping: "Stopping", "S’arrête";
    PteroOffline: "Offline", "Arrêté";
    PteroUnknown: "Unknown", "État inconnu";
    PteroSuspended: "Suspended", "Suspendu";
    PteroInstalling: "Being installed", "En cours d’installation";
    PteroMoving: "Being moved", "En cours de transfert";
    PteroRestoring: "A backup is being restored", "Sauvegarde en cours de restauration";
    PteroMaintenance: "Under maintenance", "En maintenance";
    PteroNowOffline: "The server is stopped.", "Le serveur est arrêté.";
    PteroNowStarting: "The server is starting…", "Le serveur démarre…";
    PteroNowRunning: "The server is running.", "Le serveur est en marche.";
    PteroNowStopping: "The server is stopping…", "Le serveur s’arrête…";
    PteroConsole: "Console", "Console";
    PteroStart: "Start", "Démarrer";
    PteroRestart: "Restart", "Redémarrer";
    PteroStop: "Stop", "Arrêter";
    PteroKill: "Kill", "Tuer";
    PteroKillAsk: "Kill “{}”?", "Tuer « {} » ?";
    PteroKillHint: "It stops at once, without saving. What was not written yet is lost.",
        "Il s’arrête d’un coup, sans rien enregistrer. Ce qui n’était pas encore écrit est perdu.";
    PteroJoining: "Joining the console…", "Connexion à la console…";
    PteroCommand: "Type a command…", "Tapez une commande…";
    PteroMute: "You may not send commands to this server.", "Vous n’avez pas le droit d’envoyer des commandes à ce serveur.";
    PteroAsleep: "The server is stopped: nobody would read this command.", "Le serveur est arrêté : personne ne lirait cette commande.";
    PteroLatest: "To the latest lines", "Aux dernières lignes";
    PteroCopied: "Copied", "Copié";
    PteroSend: "Upload", "Envoyer";
    PteroFetch: "Download", "Télécharger";
    PteroFetched: "Saved in Downloads", "Enregistré dans Téléchargements";
    PteroSent: "Uploaded", "Envoyé";
    PteroNoFolders: "Folders cannot be uploaded. Compress them first.", "Un dossier ne peut pas être envoyé. Compressez-le d’abord.";
    PteroDuplicate: "Duplicate", "Dupliquer";
    PteroPack: "Compress", "Compresser";
    PteroUnpack: "Extract here", "Extraire ici";
    PteroWorking: "Under way…", "En cours…";
    PteroDone: "Done", "Terminé";
    PteroDelete: "Delete", "Supprimer";
    PteroDeleteOne: "Delete “{}”?", "Supprimer « {} » ?";
    PteroDeleteAll: "Delete {} items?", "Supprimer {} éléments ?";
    PteroDeleteHint: "There is no recycle bin on the server: this cannot be undone.",
        "Il n’y a pas de corbeille sur le serveur : c’est définitif.";
    PteroOver: "Replace {}?", "Remplacer {} ?";
    PteroOverHint: "What is on the server now will be lost.", "Ce qui est actuellement sur le serveur sera perdu.";
    PteroReplace: "Replace", "Remplacer";
    PteroNotText: "This file cannot be edited here. Right-click to download it.",
        "Ce fichier ne se modifie pas ici. Clic droit pour le télécharger.";
    PteroReading: "Reading…", "Lecture…";
    PteroSaving: "Saving…", "Enregistrement…";
    PteroChanged: "Not saved", "Non enregistré";
    PteroSaved: "Saved", "Enregistré";
    PteroSave: "Save", "Enregistrer";
    PteroUnsaved: "Give up your changes?", "Abandonner vos modifications ?";
    PteroUnsavedHint: "This file has changes that are not saved on the server.",
        "Ce fichier a des modifications qui ne sont pas enregistrées sur le serveur.";
    PteroDrop: "Give up", "Abandonner";
    PteroHauling: "Files are still on their way", "Des fichiers sont encore en route";
    PteroHaulingHint: "Closing the window stops them.", "Fermer la fenêtre les arrête.";
    MusicHome: "Home", "Accueil";
    MusicMorning: "Good morning", "Bonjour";
    MusicEvening: "Good evening", "Bonsoir";
    MusicLiked: "Liked Songs", "Titres likés";
    MusicRecent: "Recently played", "Écoutés récemment";
    MusicTop: "On repeat these days", "Vos favoris du moment";
    MusicPlaylists: "Playlists", "Playlists";
    MusicAlbums: "Albums", "Albums";
    MusicArtists: "Artists", "Artistes";
    MusicSongs: "Songs", "Titres";
    MusicKindPlaylist: "Playlist", "Playlist";
    MusicKindAlbum: "Album", "Album";
    MusicKindArtist: "Artist", "Artiste";
    MusicCount: "{} songs", "{} titres";
    MusicSeeAll: "See all", "Tout voir";
    MusicNew: "New playlist", "Nouvelle playlist";
    MusicWhat: "What do you want to hear?", "Que voulez-vous écouter ?";
    MusicNotFound: "Nothing was found for this.", "Rien trouvé pour cette recherche.";
    MusicEmpty: "Nothing here yet.", "Rien ici pour l’instant.";
    MusicPlay: "Play", "Lecture";
    MusicShuffle: "Shuffle", "Aléatoire";
    MusicRepeat: "Repeat", "Répéter";
    MusicLike: "Like", "J’aime";
    MusicKeep: "Keep in your library", "Garder dans la bibliothèque";
    MusicQueue: "Up next", "À suivre";
    MusicDevices: "Devices", "Appareils";
    MusicStage: "Full view", "Plein cadre";
    MusicMore: "More", "Plus";
    MusicPosition: "Position in the song", "Position dans le titre";
    MusicOpenSpotify: "Open in Spotify", "Ouvrir dans Spotify";
    MusicFrom: "With content from Spotify", "Avec les contenus de Spotify";
    MusicNobody: "Nothing is playing", "Rien ne joue";
    MusicOn: "Playing on {}", "Lecture sur {}";
    MusicThisPc: "This PC", "Ce PC";
    MusicAddQueue: "Play after this one", "Ajouter à la suite";
    MusicAddTo: "Add to a playlist…", "Ajouter à une playlist…";
    MusicRemove: "Remove from this playlist", "Retirer de cette playlist";
    MusicGoArtist: "Go to the artist", "Voir l’artiste";
    MusicGoAlbum: "Go to the album", "Voir l’album";
    MusicSleep: "Sleep timer…", "Minuterie…";
    MusicSleepIn: "Stop in {} min", "Arrêter dans {} min";
    MusicSleepOff: "Do not stop", "Ne pas arrêter";
    MusicStyles: "Styles", "Styles";
    MusicLight: "Light", "Lumière";
    MusicFromAccent: "Accent", "Accent";
    MusicStrength: "Strength", "Force";
    MusicFollowsHint: "What is not changed here follows Windows, in the settings of Œdess.",
        "Ce qui n’est pas changé ici suit Fenêtres, dans les réglages d’Œdess.";
    MusicLinked: "Follows the settings of Œdess: accent color, glass, light or dark.",
        "Suit les réglages d’Œdess : couleur d’accent, verre, clair ou sombre.";
    MusicSettings: "Settings of Œdess", "Réglages d’Œdess";
    MusicLayout: "Layout", "Disposition";
    MusicLibrary: "Library", "Bibliothèque";
    MusicWide: "Wide", "Large";
    MusicSlim: "Slim", "Fine";
    MusicNone: "None", "Aucune";
    WidgetsTab: "Widgets", "Widgets";
    OnDesktop: "On the desktop", "Sur le bureau";
    WidgetGround: "Background", "Fond";
    GroundGlass: "Glass", "Verre";
    GroundColor: "Color", "Couleur";
    GroundSky: "Sky", "Ciel";
    GroundNone: "None", "Aucun";
    WidgetColor: "Color of the background", "Couleur du fond";
    TuneWidget: "Customize this widget…", "Personnaliser ce widget…";
    MusicFold: "Show or hide the library", "Afficher ou masquer la bibliothèque";
    MusicEdge: "Width of the library", "Largeur de la bibliothèque";
    MusicDeck: "Player", "Lecteur";
    MusicAbove: "Top", "En haut";
    MusicCovers: "Size of the covers", "Taille des pochettes";
    MusicCompact: "More songs in sight", "Plus de titres à l’écran";
    MusicBackground: "When I close the window", "Quand je ferme la fenêtre";
    MusicGoesOn: "The music goes on", "La musique continue";
    MusicStops: "It stops", "Elle s’arrête";
    MusicRows: "On the home page", "Sur l’accueil";
    MusicRowsHint: "In the order you turn them on.", "Dans l’ordre où vous les activez.";
    MusicAccount: "Account and sound", "Compte et son";
    MusicWelcome: "Your Spotify, in glass", "Votre Spotify, en verre";
    MusicWelcomeHint: "Sign in, and it plays. Spotify Premium is needed.", "Connectez-vous, et ça joue. Il faut Spotify Premium.";
    MusicStepAccount: "Your account", "Votre compte";
    MusicStepApp: "Create an app on the Spotify dashboard, with any name, for the Web API. Paste this as its redirect URI:",
        "Créez une appli sur le tableau de bord de Spotify, avec le nom que vous voulez, pour la Web API. Collez-y cette adresse de redirection :";
    MusicClient: "Client ID", "Client ID";
    MusicKey: "Soloist key", "Clé Soloist";
    MusicStepId: "Then paste its Client ID here:", "Puis collez son Client ID ici :";
    MusicOpenDashboard: "Open the dashboard", "Ouvrir le tableau de bord";
    MusicCopy: "Copy", "Copier";
    MusicCopied: "Copied", "Copié";
    MusicConnect: "Sign in to Spotify", "Se connecter à Spotify";
    MusicWaiting: "Go on in your browser…", "Continuez dans votre navigateur…";
    MusicBadId: "A Client ID is 32 letters and digits long.", "Un Client ID fait 32 lettres et chiffres.";
    MusicRefused: "Spotify said no. Check the redirect address and the Client ID.", "Spotify a refusé. Vérifiez l’adresse de redirection et le Client ID.";
    MusicStepSound: "The sound on this PC", "Le son sur ce PC";
    MusicSoundHint: "Soloist is the player without a window that Spotify makes: the sound comes out of it. Œdess gets it from Spotify, 10 MB. Without it, Œdess drives your other devices.",
        "Soloist est le lecteur sans fenêtre de Spotify : c’est lui qui sort le son. Œdess le prend chez Spotify, 10 Mo. Sans lui, Œdess pilote vos autres appareils.";
    MusicGetPlayer: "Install Soloist", "Installer Soloist";
    MusicPlayerPage: "See its page", "Voir sa page";
    MusicNoFile: "Soloist could not be downloaded. Try again, or get it from its page, then install it.",
        "Soloist n’a pas pu être téléchargé. Réessayez, ou prenez-le sur sa page puis installez-le.";
    MusicStranger: "Nothing says that this file comes from Spotify. Download it again from their page.",
        "Rien ne dit que ce fichier vient de Spotify. Retéléchargez-le depuis leur page.";
    MusicBadFile: "This file could not be opened. Download it again.", "Ce fichier n’a pas pu être ouvert. Retéléchargez-le.";
    MusicKeyHint: "Open the page, sign in to Spotify, accept the terms and generate a key. Copy it, and paste it here. Only Soloist keeps it.",
        "Ouvrez la page, connectez-vous à Spotify, acceptez les conditions et générez une clé. Copiez-la et collez-la ici. Seul Soloist la garde.";
    MusicGetKey: "Get a key", "Obtenir une clé";
    MusicSaveKey: "Use this key", "Utiliser cette clé";
    MusicBadKey: "Soloist did not take this key.", "Soloist n’a pas accepté cette clé.";
    MusicFetching: "Getting Soloist from Spotify…", "Téléchargement de Soloist chez Spotify…";
    MusicStarting: "The player is starting…", "Le lecteur démarre…";
    MusicPairing: "Only once: in the Spotify app, click the devices at the bottom right, then “Oedess”. A phone on the same Wi-Fi does as well.",
        "Une seule fois : dans l’appli Spotify, cliquez sur les appareils en bas à droite, puis sur « Oedess ». Un téléphone sur le même Wi-Fi convient aussi.";
    MusicStepAgain: "Spotify opens in your browser: accept, and come back here. That is all.",
        "Spotify s’ouvre dans votre navigateur : acceptez, puis revenez ici. C’est tout.";
    MusicOtherApp: "Another Client ID", "Autre Client ID";
    MusicWebHint: "Nothing to do: it comes with your account.", "Rien à faire : il vient avec votre compte.";
    MusicWebReady: "Ready. The player of Spotify starts with the first song.", "Prêt. Le lecteur de Spotify démarre avec le premier titre.";
    MusicUseSoloist: "A lighter player…", "Un lecteur plus léger…";
    MusicUseWeb: "The one without a key", "Celui sans clé";
    MusicNoSound: "The player of Spotify did not start.", "Le lecteur de Spotify n’a pas démarré.";
    MusicNoPremium: "Spotify only plays here with Premium.", "Spotify ne joue ici qu’avec Premium.";
    MusicOpenApp: "Open Spotify", "Ouvrir Spotify";
    MusicReady: "Ready. The sound comes out of this PC.", "Prêt. Le son sort de ce PC.";
    MusicTooOld: "Spotify wants a newer Soloist: install it again.", "Spotify demande un Soloist plus récent : réinstallez-le.";
    MusicBroken: "The player stops as soon as it starts.", "Le lecteur s’arrête dès qu’il démarre.";
    MusicRetry: "Try again", "Réessayer";
    MusicEnter: "Open my music", "Ouvrir ma musique";
    MusicOffline: "Spotify does not answer.", "Spotify ne répond pas.";
    MusicDenied: "Spotify does not allow this. Premium may be needed.", "Spotify ne le permet pas. Premium est peut-être nécessaire.";
    MusicNoDevice: "Nothing to play on: set up the sound, or open Spotify somewhere.", "Aucun appareil : réglez le son, ou ouvrez Spotify quelque part.";
    MusicSignAgain: "Sign in to Spotify again.", "Reconnectez-vous à Spotify.";
    MusicAdded: "Added", "Ajouté";
    FoldersInOwn: "Open folders in Files, and with Win+E", "Ouvrir les dossiers dans Fichiers, et avec Win+E";
    Running: "running", "ouverte";
    AskShutDown: "Shut down this PC?", "Éteindre ce PC ?";
    AskRestart: "Restart this PC?", "Redémarrer ce PC ?";
    AskSleep: "Put this PC to sleep?", "Mettre ce PC en veille ?";
    AskSignOut: "Sign out?", "Se déconnecter ?";
    InShutDown: "Shutting down in {} s", "Extinction dans {} s";
    InRestart: "Restarting in {} s", "Redémarrage dans {} s";
    InSleep: "Asleep in {} s", "En veille dans {} s";
    InSignOut: "Signing out in {} s", "Déconnexion dans {} s";
    SaveWork: "What is not saved will be lost.", "Ce qui n’est pas enregistré sera perdu.";
    OneOpen: "{} is still open.", "{} est encore ouvert.";
    ManyOpen: "{} applications are still open.", "{} applications sont encore ouvertes.";
    KeepsWork: "Everything stays open, as you left it.", "Tout reste ouvert, comme vous l’avez laissé.";
    DoShutDown: "Shut Down", "Éteindre";
    DoRestart: "Restart", "Redémarrer";
    DoSleep: "Sleep", "Veille";
    DoLock: "Lock", "Verrouiller";
    DoSignOut: "Sign Out", "Se déconnecter";
    OwnSettings: "Settings", "Réglages";
    PlainSettings: "Windows Settings", "Paramètres Windows";
    SearchAll: "Search applications, actions, or work out a sum", "Rechercher une application, une action, ou faire un calcul";
    TabLauncher: "Launcher", "Lanceur";
    PowerButtons: "Settings and power buttons", "Boutons réglages et arrêt";
    FindActions: "Find actions too: shut down, dark mode…", "Trouver aussi les actions : éteindre, mode sombre…";
    FindSums: "Work out sums", "Faire les calculs";
    FindFiles: "Find files too", "Trouver aussi les fichiers";
    WebEngine: "Search the web with", "Chercher sur le web avec";
    NoEngine: "Nothing", "Rien";
    FilterAll: "All", "Tout";
    FilterApps: "Apps", "Applis";
    FilterFiles: "Files", "Fichiers";
    FilterActions: "Actions", "Actions";
    FilterWeb: "Web", "Web";
    SearchWeb: "Search “{}” on ", "Chercher « {} » sur ";
    NoFile: "No file goes by that name", "Aucun fichier de ce nom";
    Opens: "Open", "Ouvrir";
    Timer: "Timer", "Minuteur";
    TimerHint: "How long, in minutes?", "Combien de minutes ?";
    TimerStart: "Start", "Démarrer";
    TimerEnter: "Press Enter to start it", "Entrée pour le démarrer";
    TimerPause: "Pause", "Pause";
    TimerResume: "Resume", "Reprendre";
    TimerRests: "Paused", "En pause";
    TimerStop: "Stop the timer", "Arrêter le minuteur";
    TimerLess: "Less", "Moins";
    TimerMore: "More", "Plus";
    TimerMinute: "One more minute", "Une minute de plus";
    TimerDone: "Time is up", "C’est l’heure";
    TimerDoneText: "The timer of {} has ended.", "Le minuteur de {} est terminé.";
    Connect: "Connect", "Connecter";
    Disconnect: "Disconnect", "Déconnecter";
    NotConnected: "Not connected", "Pas connecté";
    OneMoment: "One moment…", "Un instant…";
    NothingPaired: "Nothing is paired yet", "Aucun appareil associé";
    BluetoothIsOff: "Bluetooth is off", "Bluetooth est désactivé";
    Devices: "Devices", "Appareils";
    Focus: "Do not disturb", "Ne pas déranger";
    Record: "Record the screen", "Filmer l’écran";
    EditTiles: "Change the buttons", "Changer les boutons";
    TilesDone: "Done", "Terminé";
    TilesHint: "Drag to move, click to take out", "Glissez pour déplacer, cliquez pour retirer";
    TilesMore: "Click to add", "Cliquez pour ajouter";
    AddTile: "Add: ", "Ajouter : ";
    RemoveTile: "Take out: ", "Retirer : ";
    OnCall: "On a call", "En appel";
    MicOff: "Mute the microphone", "Couper le micro";
    MicIsOff: "Microphone off", "Micro coupé";
    BackToCall: "Back to the call", "Revenir à l’appel";
    MicHint: "Windows mutes the microphone: the program itself will not show it.", "C’est Windows qui coupe le micro : l’appli elle-même ne l’affiche pas.";
    CallCard: "Card beside the dock during calls", "Carte près du dock pendant les appels";
    CopySum: "Enter copies the result", "Entrée copie le résultat";
    AskBefore: "Before shutting down", "Avant d’éteindre";
    AskScreen: "Full screen", "Plein écran";
    AskClick: "Second click", "Second clic";
    AskNever: "Do not ask", "Sans demander";
    AskForSleep: "Ask before sleep too", "Demander aussi avant la veille";
    GoesBy: "Without an answer, goes ahead after", "Sans réponse, continuer après";
    GoesNever: "Never", "Jamais";
    TabUpdates: "Updates", "Mises à jour";
    VersionLabel: "Version", "Version";
    WhenNew: "A new version", "Une nouvelle version";
    NewAuto: "Install", "L’installer";
    NewNotify: "Tell me", "Me le dire";
    NewOff: "Do nothing", "Ne rien faire";
    LookNow: "Look now", "Vérifier";
    InstallNow: "Install", "Installer";
    UpNever: "Not looked for yet", "Pas encore vérifié";
    UpLooking: "Asking GitHub…", "GitHub est interrogé…";
    UpLatest: "This is the latest version", "C’est la dernière version";
    UpReady: "Version {} is ready", "La version {} est prête";
    UpSilent: "GitHub does not answer", "GitHub ne répond pas";
    UpBroken: "Version {} could not be downloaded", "La version {} n’a pas pu être téléchargée";
    UpMissed: "Version {} could not be put in place", "La version {} n’a pas pu être installée";
    UpBuilt: "This copy was built here: it is yours to replace", "Cette copie a été compilée ici : à vous de la remplacer";
    UpAutoHint: "Once a day, GitHub is asked for the list of versions, and nothing is sent. What is new puts itself in place when nobody has used the PC for ten minutes. Terminals and folders stay open.",
        "Une fois par jour, la liste des versions est demandée à GitHub, sans rien envoyer. La nouvelle s’installe quand personne n’a touché au PC depuis dix minutes. Les terminaux et les dossiers restent ouverts.";
    UpNotifyHint: "Once a day, GitHub is asked for the list of versions, and nothing is sent. A bubble says when there is a new one.",
        "Une fois par jour, la liste des versions est demandée à GitHub, sans rien envoyer. Une bulle prévient quand il y en a une nouvelle.";
    UpOffHint: "GitHub is only asked when you press the button.", "GitHub n’est interrogé que si vous appuyez sur le bouton.";
    WhatIsNew: "What is new", "Les nouveautés";
    UpdateReady: "Œdess {} is ready", "Œdess {} est prêt";
    UpdateReadyText: "Click to install it. It takes a few seconds.", "Cliquer pour l’installer. Cela prend quelques secondes.";
    UpdateDone: "Œdess {} is in place", "Œdess {} est en place";
    UpdateDoneText: "Click to see what is new.", "Cliquer pour voir les nouveautés.";
    UpdateTo: "Update to {}…", "Passer à la version {}…";
    LookUpdates: "Check for Updates", "Mises à jour";
    TabSnow: "Snow", "Neige";
    LetItSnow: "Let it snow", "Qu’il neige";
    SnowAmount: "How much falls", "Quantité";
    SnowSize: "Size of the flakes", "Taille des flocons";
    SnowWind: "Wind", "Vent";
    SnowDepth: "How deep it gets", "Épaisseur au sol";
    SnowPlay: "Take it in hand", "Jouer avec la neige";
    SnowHint: "It settles on windows, on the dock and at the foot of the screen. Take some to make a ball, throw it, or roll it along to make it grow. One big ball put on another: you will see. A game or a film in full screen is never snowed on.",
        "Elle se pose sur les fenêtres, sur le dock et au pied de l’écran. Prenez-en pour faire une boule, lancez-la, ou roulez-la pour la faire grossir. Une grosse boule posée sur une autre : vous verrez. Il ne neige jamais sur un jeu ou un film en plein écran.";
    SweepSnow: "Clear It Away", "Déneiger";
    StopSnow: "Stop Snowing", "Arrêter la neige";
    SnowSettings: "Snow Settings…", "Réglages de la neige…";
    AskHint: "Enter confirms, Escape or a click elsewhere cancels.", "Entrée confirme, Échap ou un clic ailleurs annule.";
}

/// `10.4 GB` / `10,4 Go`; switches to MB below one gigabyte.
pub fn bytes(n: u64, l: Lang) -> String {
    let (gb, mb) = if l == Lang::Fr { ("Go", "Mo") } else { ("GB", "MB") };
    let g = n as f64 / (1u64 << 30) as f64;
    if n < 1 << 20 {
        // Rounded up: a file of ten bytes is not an empty one.
        return format!("{} {}", n.div_ceil(1024), if l == Lang::Fr { "Ko" } else { "KB" });
    }
    if g >= 1.0 { format!("{} {gb}", decimal(g, l)) } else { format!("{:.0} {mb}", n as f64 / (1u64 << 20) as f64) }
}

/// Whole gigabytes, or terabytes, where the last hundred megabytes do not matter.
pub fn gigabytes(n: u64, l: Lang) -> String {
    let (tb, gb) = if l == Lang::Fr { ("To", "Go") } else { ("TB", "GB") };
    let g = n as f64 / (1u64 << 30) as f64;
    if g >= 1000.0 { format!("{} {tb}", decimal(g / 1024.0, l)) } else { format!("{g:.0} {gb}") }
}

/// Transfer rate: `1.2 MB/s`, `340 KB/s`.
pub fn rate(per_second: f64, l: Lang) -> String {
    let (mb, kb) = if l == Lang::Fr { ("Mo/s", "Ko/s") } else { ("MB/s", "KB/s") };
    if per_second >= 1e6 { format!("{} {mb}", decimal(per_second / 1e6, l)) } else { format!("{:.0} {kb}", per_second / 1e3) }
}

/// `2 d 5 h`, `3 h 12`, `48 min`.
pub fn duration(minutes: u64, l: Lang) -> String {
    let (d, h, m) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    let day = if l == Lang::Fr { "j" } else { "d" };
    match (d, h) {
        (1.., _) => format!("{d} {day} {h} h"),
        (0, 1..) => format!("{h} h {m:02}"),
        _ => format!("{m} min"),
    }
}

pub fn percent(v: f32, l: Lang) -> String {
    let n = decimal(v as f64 * 100.0, l);
    if l == Lang::Fr { format!("{n} %") } else { format!("{n}%") }
}

pub fn decimal(v: f64, l: Lang) -> String {
    let s = format!("{v:.1}");
    if l == Lang::Fr { s.replace('.', ",") } else { s }
}

/// How long ago something happened, in as few words as possible.
pub fn ago(minutes: u32, l: Lang) -> String {
    match (minutes, l) {
        (0, _) => S::JustNow.get(l).into(),
        (1..60, _) => format!("{minutes} min"),
        (60..1440, _) => format!("{} h", minutes / 60),
        (_, Lang::En) => format!("{} d", minutes / 1440),
        (_, Lang::Fr) => format!("{} j", minutes / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_the_language() {
        assert_eq!(bytes(11_210_000_000, Lang::En), "10.4 GB");
        assert_eq!(bytes(11_210_000_000, Lang::Fr), "10,4 Go");
        assert_eq!(bytes(550 << 20, Lang::En), "550 MB");
        assert_eq!((bytes(10, Lang::En), bytes(0, Lang::Fr), bytes(300 << 10, Lang::Fr)), ("1 KB".into(), "0 Ko".into(), "300 Ko".into()));
        assert_eq!(percent(0.037, Lang::Fr), "3,7 %");
        assert_eq!((gigabytes(64 << 30, Lang::Fr), gigabytes(1863 << 30, Lang::En)), ("64 Go".into(), "1.8 TB".into()));
        assert_eq!((rate(1.24e6, Lang::Fr), rate(3.4e5, Lang::En)), ("1,2 Mo/s".into(), "340 KB/s".into()));
        assert_eq!([3205, 192, 48].map(|m| duration(m, Lang::Fr)), ["2 j 5 h", "3 h 12", "48 min"]);
    }

    #[test]
    fn language_is_picked_from_the_setting_then_the_system() {
        assert_eq!(Lang::pick("auto", "fr-FR"), Lang::Fr);
        assert_eq!(Lang::pick("en", "fr-FR"), Lang::En);
        assert_eq!(Lang::pick("auto", "de-DE"), Lang::En);
    }
}
