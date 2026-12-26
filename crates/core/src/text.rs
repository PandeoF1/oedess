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
    SettingsMenu: "oedess Settings…", "Réglages d’oedess…";
    WindowsSettings: "Windows Settings…", "Paramètres Windows…";
    TaskManager: "Task Manager", "Gestionnaire des tâches";
    Lock: "Lock Screen", "Verrouiller l’écran";
    Sleep: "Sleep", "Suspendre l’activité";
    Restart: "Restart…", "Redémarrer…";
    ShutDown: "Shut Down…", "Éteindre…";
    Confirm: "Click again to confirm", "Cliquer encore pour confirmer";
    Quit: "Quit oedess", "Quitter oedess";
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
    Search: "Search", "Rechercher";
    ControlCenter: "Quick Settings", "Réglages rapides";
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
    Used: "Used", "Utilisé";
    Processes: "Processes", "Processus";
    Cores: "Cores", "Cœurs";
    Modules: "Modules", "Barrettes";
    Appearance: "Appearance", "Apparence";
    Glass: "Glass", "Verre";
    General: "General", "Général";
    Style: "Style", "Style";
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
    LiveHint: "Refracts windows and videos too. Uses the GPU while something moves behind, and hides oedess from screenshots.",
        "Réfracte aussi les fenêtres et les vidéos. Utilise le GPU quand ça bouge derrière, et masque oedess des captures d’écran.";
    SolidHint: "No transparency: the lightest and the most readable.", "Aucune transparence : le plus léger et le plus lisible.";
    Refraction: "Refraction", "Réfraction";
    Frost: "Blur", "Flou";
    Tint: "Tint", "Teinte";
    Dispersion: "Dispersion", "Dispersion";
    IconSize: "Icon size", "Taille des icônes";
    Magnification: "Magnification", "Agrandissement";
    Icons: "Icons", "Icônes";
    IconTile: "Tiles", "Tuiles";
    IconNatural: "Original", "D’origine";
    IconMono: "Glass", "Verre";
    IconTinted: "Tinted", "Teintées";
    Visibility: "Visibility", "Affichage";
    Always: "Always", "Toujours";
    Overlay: "Over windows", "Par-dessus";
    AutoHide: "Auto-hide", "Masquage auto";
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
    Reset: "Reset to style defaults", "Revenir aux valeurs du style";
    OpenConfig: "Open config.toml", "Ouvrir config.toml";
    ConfigError: "config.toml could not be read", "config.toml est illisible";
    Close: "Close", "Fermer";
    Running: "running", "ouverte";
}

/// `10.4 GB` / `10,4 Go`; switches to MB below one gigabyte.
pub fn bytes(n: u64, l: Lang) -> String {
    let (gb, mb) = if l == Lang::Fr { ("Go", "Mo") } else { ("GB", "MB") };
    let g = n as f64 / (1u64 << 30) as f64;
    if g >= 1.0 { format!("{} {gb}", decimal(g, l)) } else { format!("{:.0} {mb}", n as f64 / (1u64 << 20) as f64) }
}

pub fn percent(v: f32, l: Lang) -> String {
    let n = decimal(v as f64 * 100.0, l);
    if l == Lang::Fr { format!("{n} %") } else { format!("{n}%") }
}

pub fn decimal(v: f64, l: Lang) -> String {
    let s = format!("{v:.1}");
    if l == Lang::Fr { s.replace('.', ",") } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_the_language() {
        assert_eq!(bytes(11_210_000_000, Lang::En), "10.4 GB");
        assert_eq!(bytes(11_210_000_000, Lang::Fr), "10,4 Go");
        assert_eq!(bytes(550 << 20, Lang::En), "550 MB");
        assert_eq!(percent(0.037, Lang::Fr), "3,7 %");
    }

    #[test]
    fn language_is_picked_from_the_setting_then_the_system() {
        assert_eq!(Lang::pick("auto", "fr-FR"), Lang::Fr);
        assert_eq!(Lang::pick("en", "fr-FR"), Lang::En);
        assert_eq!(Lang::pick("auto", "de-DE"), Lang::En);
    }
}
