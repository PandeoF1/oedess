// Œdess glass for Firefox: the settings the theme needs. Read by Firefox each time it starts.

// Load chrome/userChrome.css and chrome/userContent.css.
user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);

// Windows blurs what is behind the window, the menus and the panels. 2 is acrylic, the blur of the desktop as it is.
user_pref("widget.windows.mica", true);
user_pref("widget.windows.mica.popups", 1);
user_pref("widget.windows.mica.toplevel-backdrop", 2);

// See the desktop through the new tab page as well. Off, because it takes the background away from every page:
// sites that rely on the default one get it back in white, and dark ones among them can no longer be read.
// user_pref("browser.tabs.allow_transparent_browser", true);
