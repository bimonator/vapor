// Language of the interface. German is written in the code, English comes from the table below. Loaded first.

const LANG = localStorage.getItem('lang') || (navigator.language.startsWith('de') ? 'de' : 'en');
const LOCALE = { de: 'de-DE', en: 'en-GB' }[LANG];
document.documentElement.lang = LANG;

// {} stands for a value. Texts missing here are the same in both languages.
const EN = {
  // title bar, sidebar, library
  'Menü': 'Menu', 'Zurück': 'Back', 'Vor': 'Forward',
  'GOG lehnt die Anmeldung ab oder ist nicht erreichbar. Bitte in den Einstellungen neu anmelden': 'GOG refuses the sign-in or cannot be reached. Please sign in again in the settings', 'Das Spiel gehört nicht zu diesem GOG-Konto': 'This game does not belong to this GOG account',
  'Bereite {} vor …': 'Preparing {} …', 'Bereitet vor': 'Preparing', 'Abbrechen und löschen': 'Cancel and delete', 'Anhalten': 'Pause', 'geht später weiter': 'continues later', 'Weiter laden': 'Continue', 'Anderer Ordner': 'Other folder', 'lädt dort': 'loads there',
  '{} ist bereit': '{} is ready', '{}: {}': '{}: {}', '{}: {} %, {} MB/s, noch {}': '{}: {}%, {} MB/s, {} left', 'Update anhalten': 'Pause update', 'Nach Update suchen': 'Check for update', 'Deinstallieren': 'Uninstall', '{} deinstallieren?': 'Uninstall {}?',
  'Der ganze Ordner wird gelöscht, auch Mods und Spielstände darin: {}': 'The whole folder is deleted, with mods and saves in it: {}', '{} ist gelöscht': '{} is deleted', 'Lösche {} …': 'Deleting {} …', 'Behalten': 'Keep',
  '{} fehlt neben Vapor': '{} is missing next to Vapor', 'Das Spiel gibt es nur über den Launcher von {}': 'This game only comes through the launcher of {}', 'Auf dem Laufwerk ist zu wenig Platz': 'There is not enough space on the drive',
  'Es gibt ein Update. Bitte erst im Menü des Spiels aktualisieren': 'There is an update. Please update first in the menu of the game', 'Der Download ist abgebrochen: {}': 'The download stopped: {}',
  'Der Download ist nicht vollständig. Ein neuer Versuch macht dort weiter': 'The download is not complete. Trying again continues there', 'GOG hat für das Spiel keinen Download': 'GOG has no download for this game', 'Keine Verbindung zum Shop': 'No connection to the shop',
  'Dieses Spiel verwaltet der Launcher des Shops': 'This game is managed by the launcher of the shop', 'Es lädt schon ein Spiel': 'A game is already loading', 'Bitte zuerst in den Einstellungen anmelden': 'Please sign in first in the settings',
  'Das Spiel liegt auf einem anderen Laufwerk. Bitte erst zurückverschieben': 'The game is on another drive. Please move it back first', 'Diesen Ordner hat nicht Vapor angelegt: {}': 'Vapor did not make this folder: {}',
  'Nicht alles ließ sich löschen ({}). Rest liegt in {}': 'Not everything could be deleted ({}). The rest is in {}', 'Das Spiel wird gerade aktualisiert': 'The game is being updated', 'Das Spiel verlangt Administratorrechte. Bitte Vapor dafür als Administrator starten': 'The game asks for administrator rights. Please start Vapor as administrator for it', 'legendary konnte das Spiel nicht starten': 'legendary could not start the game',
  'Dieser Ordner geht nicht. Bitte einen auf einem eigenen Laufwerk ohne Sonderzeichen wie & oder % wählen': 'This folder does not work. Please choose one on a local drive without characters like & or %', 'In diesen Ordner darf Vapor nicht schreiben: {}': 'Vapor may not write to this folder: {}',
  'Konten': 'Accounts', 'Nicht angemeldet': 'Not signed in', 'Anmeldung abgelaufen': 'Sign-in expired', 'Anmelden': 'Sign in', 'Abmelden': 'Sign out',
  'Nicht installierte Spiele verschwinden aus der Bibliothek': 'Games that are not installed disappear from the library',
  'Epic und GOG: Du meldest dich direkt beim Anbieter an, Vapor speichert kein Passwort. Spiele von Ubisoft, Rockstar und EA findet Vapor von selbst, sobald sie installiert sind': 'Epic and GOG: you sign in on the shop\'s own page, Vapor stores no password. Games from Ubisoft, Rockstar and EA show up by themselves once they are installed',
  '{} Spiele, ohne Anmeldung aus Steam gelesen': '{} games, read from Steam without signing in', 'Keine Spiele gefunden. Steam muss installiert und dort angemeldet sein': 'No games found. Steam has to be installed and signed in',
  '{} übernimmt die Installation. Danach steht das Spiel hier als installiert': '{} takes over the installation. After that the game shows up here as installed',
  '1 Spiel von {} dazugekommen': '1 game from {} added', '{} Spiele von {} dazugekommen': '{} games from {} added',
  'Die Anmeldung ist abgelaufen. Bitte in den Einstellungen neu anmelden': 'The sign-in has expired. Please sign in again in the settings', 'Die Anmeldung wurde abgelehnt': 'The sign-in was refused',
  'Epic will noch etwas bestätigt haben. Bitte einmal auf epicgames.com anmelden': 'Epic wants you to confirm something first. Please sign in once on epicgames.com',
  'Unerwartete Antwort bei der Anmeldung ({})': 'Unexpected answer while signing in ({})', 'Unerwartete Antwort von GOG': 'Unexpected answer from GOG', 'Der Shop kennt das Spiel nicht mehr': 'The shop no longer knows this game',
  'Zum Installieren fehlt der Epic Games Launcher. Es gibt ihn auf epicgames.com': 'Installing needs the Epic Games Launcher. You can get it at epicgames.com',
  'Öffne die Anmeldung …': 'Opening the sign-in …', 'Entfernte Spiele': 'Removed games', 'Zurückholen': 'Bring back', '{} zurückholen': 'Bring back {}', '{} ist wieder in der Bibliothek': '{} is back in the library',
  '{} ist entfernt. Zurückholen geht in den Einstellungen': '{} is removed. You can bring it back in the settings',
  'Vapor arbeitet noch an deinen Spielen. Wirklich beenden? Downloads und Verkleinern gehen beim nächsten Mal weiter, Verschieben oder Packen beginnt von vorn.': 'Vapor is still working on your games. Really quit? Downloads and making games smaller continue next time, moving or packing starts over.',
  'Bereiche': 'Sections', 'Bibliothek': 'Library', 'Spieleordner': 'Game folder',
  'Hast du einen Ordner für Spiele ohne Launcher?': 'Do you have a folder for games without a launcher?', 'Vapor behält ihn im Blick. Was du dort hineinlegst, steht kurz darauf mit Cover und Infos in deiner Bibliothek. In den Einstellungen kannst du ihn jederzeit ändern.': 'Vapor keeps an eye on it. Whatever you put there shows up in your library with cover and details shortly after. You can change it in the settings at any time.',
  'Hab ich nicht': 'I have none', 'Ordner auswählen': 'Choose folder', 'Noch kein Ordner ausgewählt': 'No folder chosen yet', 'Ordner mit deinen Spielen wählen': 'Choose the folder with your games', 'Bitte einen Ordner wählen, in dem nur Spiele liegen': 'Please choose a folder that holds nothing but games', 'Ordner fehlt: {}': 'Folder is missing: {}',
  'Zielen mit L2': 'Aiming with L2', 'Schießen mit R2': 'Shooting with R2', 'Aus': 'Off', 'Steuert das Spiel die Trigger selbst, lass beide auf Aus': 'If the game controls the triggers itself, leave both off', 'Unbekannte Stärke': 'Unknown strength',
  'Eigene Lichtfarbe': 'Own light colour', 'Farbe': 'Colour',
  'Spieltipp': 'Picks', 'Spiel des Tages': 'Game of the day', 'Heute bis zu {} Spieler': 'Up to {} players today', 'Von deinen installierten Spielen spielen dieses heute die meisten auf Steam': 'Of your installed games, this one has the most players on Steam today', 'Shops': 'Shops', 'Einstellungen': 'Settings',
  'Minimieren': 'Minimise', 'Maximieren': 'Maximise', 'Verkleinern': 'Restore', 'Schließen': 'Close', 'Spiel hinzufügen': 'Add game',
  'Emulatoren': 'Emulators', 'Bibliotheken neu einlesen': 'Scan libraries again', 'Beenden': 'Quit', 'Alle Spiele': 'All games',
  'Filter löschen': 'Clear filters', 'Suchen': 'Search', 'Spiele suchen': 'Search games', 'Neue Kategorie': 'New category',
  'Genres und Launcher': 'Genres and launchers', 'Eigene Spiele': 'My own games', 'Favoriten': 'Favourites',
  'Installiert': 'Installed', 'Nicht installiert': 'Not installed', '{} von {}': '{} of {}', '{}, nicht installiert': '{}, not installed',
  '{} Spiele': '{} games', '{} Spielen installiert': '{} games installed', 'Kategorie {} bearbeiten': 'Edit category {}', 'Bearbeiten': 'Edit',
  'Mehr zu {}': 'More about {}', 'Mehr': 'More', '{} installieren': 'Install {}', 'Installieren': 'Install', 'Lädt {} %': 'Loading {}%',
  'Steam lädt noch': 'Steam is still downloading', 'Installieren auf': 'Install on', 'Laufwerk {}': 'Drive {}', '{} frei': '{} free', 'Steam-Standard': 'Steam default', 'wie dort eingestellt': 'as set there', 'Steam startet': 'Steam is starting', 'Ordner fehlt': 'Folder is missing', '{}: Steam hat noch eine Frage und öffnet sein Fenster': '{}: Steam has a question and opens its window',
  'Spielen': 'Play', 'Entpacken': 'Unpack', 'Spielseite': 'Game page', 'Vorheriges Spiel': 'Previous game', 'Nächstes Spiel': 'Next game',
  'Sortierung': 'Sort by', 'Alphabetisch': 'Alphabetical', 'Zuletzt gespielt': 'Last played', 'Spielzeit': 'Play time',
  'Kein Spiel passt zu Suche und Filter.': 'No game matches the search and filters.',
  'Noch keine Spiele. Installierte Launcher werden beim Start eingelesen. Bei Epic und GOG meldest du dich in den Einstellungen unter „Konten“ an. Eigene Spiele über „Spiel hinzufügen“ oder per Ziehen der .exe ins Fenster. Emulatoren und Recomps richtest du im Menü oben links ein.':
    'No games yet. Installed launchers are read at the start. For Epic and GOG, sign in under “Accounts” in the settings. Add your own games with “Add game” or drag the .exe into the window. Set up emulators and recomps in the menu at the top left.',
  '{} Spiele importiert.': '{} games imported.', 'Lese Bibliotheken …': 'Reading libraries …', 'Programm': 'Program',
  'Vapor lädt Version {} und startet dann neu. Bibliothek und Einstellungen bleiben': 'Vapor is getting version {} and then restarts. Your library and settings stay', 'Vapor ist jetzt auf Version {}': 'Vapor is now on version {}', 'Lädt Version {} und startet Vapor neu': 'Gets version {} and restarts Vapor',
  '{}. Stattdessen die Seite mit dem Download öffnen?': '{}. Open the download page instead?', 'Der Download ist beschädigt. Bitte noch einmal versuchen': 'The download is damaged. Please try again',
  'Das Update läuft schon': 'The update is already running', 'Diese Version lässt sich nur von Hand laden': 'This version can only be downloaded by hand',
  'Vapor lädt noch ein Spiel. Bitte danach aktualisieren': 'Vapor is still loading a game. Please update after that', 'Vapor arbeitet gerade an deinen Spielen. Bitte danach aktualisieren': 'Vapor is working on your games right now. Please update after that', 'Es läuft gerade ein Spiel. Bitte danach aktualisieren': 'A game is running. Please update after that',
  'Vapor ist aktuell': 'Vapor is up to date', 'Suche nach Update …': 'Looking for an update …', '{} laden': 'Get {}', 'Version {} ist da': 'Version {} is out',
  '{}, Spielseite öffnen': '{}, open game page', '{} gespielt': '{} played', 'Noch nicht gespielt': 'Not played yet', 'zuletzt {}': 'last on {}', '{} Minuten': '{} minutes', '{} Stunden': '{} hours',
  // filters, categories, menu of a game
  'Abenteuer': 'Adventure', 'Rollenspiel': 'Role-playing', 'Open World': 'Open world', 'Strategie': 'Strategy', 'Rennspiel': 'Racing', 'Sport': 'Sports',
  'Kampfspiel': 'Fighting', 'Rätsel': 'Puzzle', 'Jump and Run': 'Platformer', 'Einzelspieler': 'Single player', 'Koop': 'Co-op',
  'Meine': 'Mine', 'Merkmal': 'Feature', 'Kategorie bearbeiten': 'Edit category', 'Bitte mindestens ein Spiel ankreuzen': 'Please tick at least one game',
  'Mod-Ordner wählen': 'Choose mod folder', 'Mod-Ordner gemerkt': 'Mod folder saved', 'Spielordner öffnen': 'Open game folder', 'Pfad kopieren': 'Copy path',
  'Pfad kopiert': 'Path copied', 'Mod-Ordner öffnen': 'Open mod folder', 'Mod-Ordner ändern': 'Change mod folder', 'Mod-Ordner festlegen': 'Set mod folder',
  'Kategorien': 'Categories', 'Eigenschaften': 'Properties', 'Kategorie löschen': 'Delete category', 'Abbrechen': 'Cancel', 'Speichern': 'Save',
  // news page
  'Ansicht': 'View', 'Alles': 'Everything', 'Meldungen': 'Articles', 'Angebote': 'Deals', 'Neu laden': 'Reload',
  'Gerade kostenlos': 'Free right now', 'Kostenlos': 'Free', 'bis {}': 'until {}', '−{} %': '−{}%',
  'Hier gibt es gerade nichts.': 'Nothing here right now.', 'Nicht erreichbar: {}': 'Not reachable: {}',
  // what to play
  'Was zock ich heute': 'What to play today',
  'Noch ist kein Spiel installiert': 'No game is installed yet', 'Laune': 'Mood', 'Überrasch mich': 'Surprise me', 'Ballern': 'Shoot things',
  'Geschichte erleben': 'Live a story', 'Welt erkunden': 'Explore a world', 'Grübeln': 'Think hard', 'Gruseln': 'Get scared', 'Gas geben': 'Go fast',
  'Hüpfen': 'Jump around', 'Mit Freunden': 'With friends',
  // tips
  'Hier liegen alle Spiele, sortiert nach Launcher': 'All your games live here, sorted by launcher',
  'Greif die Karte und schüttel sie, ein Klick öffnet das Spiel': 'Grab the card and shake it, a click opens the game',
  'Hier meldest du dich bei Epic und GOG an und stellst Design, Sprache und Cover ein': 'Sign in to Epic and GOG here, and set the design, language and covers',
  'Überspringen': 'Skip', 'Weiter': 'Next', 'Fertig': 'Done',
  // themes
  'Nachtstadt': 'Night city', 'Kirschblüte': 'Cherry blossom', 'Koi-Teich': 'Koi pond', 'Wüste': 'Desert', 'Weltall': 'Outer space', 'Winterwald': 'Winter forest', 'Standard': 'Standard',
  // settings
  'Ändern': 'Change',
  'Sprache': 'Language', 'Wie Windows': 'Same as Windows',
  'Mit Windows starten': 'Start with Windows',
  'Startanimation': 'Start animation', 'Seite öffnen': 'Open page',
  'API-Key': 'API key',
  'Key passt. Bilder kommen jetzt zuerst von SteamGridDB': 'The key works. Pictures now come from SteamGridDB first', 'Key wird geprüft …': 'Checking the key …',
  'Noch kein Key gespeichert': 'No key saved yet', 'Key passt. Bilder werden geholt, {} von {}': 'The key works. Fetching pictures, {} of {}',
  '{}. Der Key wurde nicht gespeichert': '{}. The key was not saved',
  'Fehler melden': 'Report a bug',
  'Was geht nicht': 'What does not work', 'Was hast du davor gemacht': 'What did you do before', 'Letzte Fehlermeldung anhängen': 'Attach the last error message', 'Auf GitHub öffnen': 'Open on GitHub',
  // game page
  'Errungenschaften': 'Achievements', 'Letztes Update': 'Last update', 'Shopseite': 'Store page', 'Favorit': 'Favourite',
  'Neuigkeiten und Updates': 'News and updates', 'Communityhub': 'Community hub', 'Diskussionen': 'Discussions', 'Nie': 'Never', 'Konsole': 'Console', 'Spieldatei': 'Game file', 'Ordner': 'Folder',
  'Neuigkeiten konnten nicht geladen werden.': 'The news could not be loaded.', 'Errungenschaften konnten nicht geladen werden.': 'The achievements could not be loaded.',
  'Update / Patchnotizen': 'Update / patch notes', 'Neuigkeiten': 'News', 'Auf Steam ansehen': 'View on Steam', 'Neueste Meldung': 'Latest post', 'Letzte Screenshots': 'Latest screenshots', 'Strg': 'Ctrl', 'Umschalt': 'Shift', 'Taste drücken': 'Press a key', 'Nimm eine F-Taste, den Ziffernblock oder Strg und Alt mit einem Buchstaben oder einer Ziffer': 'Use an F key, the number pad, or Ctrl and Alt with a letter or a digit', 'Im Spiel': 'In the game', 'Liegt danach unter Bilder, Vapor. Bei Steam-Spielen macht ihn Steam': 'Saved under Pictures, Vapor. In Steam games Steam takes it', 'Leistungsanzeige': 'Performance display',
  'FPS, Grafikkarte, Prozessor und Speicher als kleine Zahlen über dem Spiel, sobald du die Taste drückst. Gemessen wird nur, solange sie zu sehen sind': 'FPS, graphics card, processor and memory as small numbers over the game once you press the key. It only measures while they are in sight', 'Taste zum Ein- und Ausblenden': 'Key to show and hide it', 'FPS mitzählen': 'Count FPS', 'Erlauben': 'Allow',
  'Drück sie im Spiel. Im Vollbild muss es „randlos“ sein': 'Press it in the game. Full screen has to be “borderless”', 'Diese Taste benutzt schon ein anderes Programm, zum Beispiel NVIDIA. Klick und nimm eine andere': 'Another program already uses this key, for example NVIDIA. Click and choose another one',
  'Erlaubt. Melde dich einmal bei Windows ab und wieder an, dann zählt Vapor mit': 'Allowed. Sign out of Windows and in again once, then Vapor counts them', 'Windows verlangt dafür einmal deine Erlaubnis. Vapor nimmt dich in die Gruppe „Leistungsprotokollbenutzer“ auf. Alles andere geht auch ohne': 'Windows needs your permission for this once. Vapor adds you to the group “Performance Log Users”. Everything else works without it',
  'Windows hat die Erlaubnis nicht erteilt': 'Windows did not give the permission', 'Diese Taste geht nicht': 'This key does not work', 'Läuft': 'Running', 'Beenden': 'Stop', '{} läuft': '{} is running', '{} beenden? Nicht gespeicherter Fortschritt geht verloren.': 'Stop {}? Progress that is not saved is lost.', 'Beende {} …': 'Stopping {} …', '{} ist beendet': '{} has stopped', 'Spiel beenden': 'Stop game', 'Das Spiel läuft als Administrator und wurde nicht beendet': 'The game runs as administrator and was not stopped', 'Verstecken': 'Hide', 'Wieder anzeigen': 'Unhide', 'Versteckte Spiele': 'Hidden games', 'Der ganze Ordner kommt in den Papierkorb, auch Mods und Spielstände darin: {}': 'The whole folder goes to the recycle bin, with mods and saves in it: {}', '{} übernimmt das Deinstallieren': '{} takes over uninstalling', 'Deinstalliere das Spiel in den Windows-Einstellungen': 'Uninstall the game in the Windows settings', 'Nicht gelöscht. Läuft noch etwas aus dem Ordner?': 'Not deleted. Is something from the folder still running?', 'Ordner öffnen': 'Open folder', 'Screenshot vom {}': 'Screenshot from {}', 'Screenshot gespeichert': 'Screenshot saved', 'Screenshot fehlgeschlagen': 'Screenshot failed', 'Noch keine Screenshots': 'No screenshots yet', 'Neueres Bild': 'Newer picture', 'Älteres Bild': 'Older picture', 'Keine Neuigkeiten zu diesem Spiel gefunden.': 'No news found for this game.',
  'Verborgene Errungenschaft': 'Hidden achievement', '{} % der Spieler': '{}% of players', 'Freigeschaltet am {}': 'Unlocked on {}', '{}: fertig': '{}: done', 'Gespeichert': 'Saved', 'Freigeschaltet: {}/{} ({} %)': 'Unlocked: {}/{} ({}%)', 'Freigeschaltet am {} · {}': 'Unlocked on {} · {}',
  'Ausstehende Errungenschaften': 'Achievements to go', '{} Errungenschaften möglich': '{} achievements possible', 'Außerhalb von Steam hakst du unter „Alle anzeigen“ selbst ab': 'Outside Steam you tick them off yourself under “Show all”', '{} geschafft': '{} done',
  // Vapor's own achievements, players and prices, controllers, new free games
  'Vapor-Erfolge': 'Vapor achievements', 'Erster Start': 'First start', '1 Stunde': '1 hour', '{} Starts': '{} starts', 'Als Nächstes: {}': 'Up next: {}',
  'Spieler und Preis': 'Players and price', 'Spieler': 'Players', 'Preis': 'Price', 'auf Steam': 'on Steam', 'spielen gerade auf Steam': 'playing on Steam right now',
  'Vapor misst ab jetzt jede Stunde mit, solange es läuft. Der Graph beginnt mit der zweiten Messung': 'Vapor now measures every hour while it runs. The graph starts with the second measurement',
  '{} vom {} bis {}: zwischen {} und {}, zuletzt {}': '{} from {} to {}: between {} and {}, last {}', '{} im Browser öffnen': 'Open {} in the browser',
  'Tiefster Preis bisher: {} am {}': 'Lowest price so far: {} on {}', 'Andere Shops in US-Dollar, von CheapShark': 'Other shops in US dollars, from CheapShark',
  'PlayStation-Controller': 'PlayStation controller', 'Xbox-Controller': 'Xbox controller', 'Nintendo-Controller': 'Nintendo controller', 'Kreuz': 'Cross', 'Kreis': 'Circle', 'Quadrat': 'Square', 'Dreieck': 'Triangle',
  'Taste im Spiel und Taste auf deinem Controller': 'Button in the game and button on your controller',
  'Tasten einmal im Emulator zuordnen, danach merkt er sie sich': 'Assign the buttons once in the emulator, it remembers them',
  'Steam nennt für dieses Spiel keinen Controller. Stimmt das nicht, kreuze es in den Eigenschaften an': 'Steam lists no controller for this game. If that is wrong, tick it in the properties',
  'Ob das Spiel Controller kann, weiß Vapor nicht. Du kannst es in den Eigenschaften ankreuzen': 'Vapor does not know if the game supports controllers. You can tick it in the properties',
  'Vapor macht daraus einen Xbox-Controller, solange das Spiel läuft. Starte es dafür hier': 'Vapor turns it into an Xbox controller while the game runs. Start it here for that',
  'Spiel startet, aber ohne Xbox-Übersetzung: {}': 'The game starts, but without the Xbox translation: {}',
  'HidHide ist nicht installiert': 'HidHide is not installed', 'HidHide hat den Controller nicht versteckt': 'HidHide did not hide the controller', 'viiper.exe fehlt neben Vapor': 'viiper.exe is missing next to Vapor',
  'VIIPER startet nicht': 'VIIPER does not start', 'VIIPER antwortet anders als erwartet': 'VIIPER gave an unexpected answer',
  'Windows erkennt den virtuellen Controller nicht. Ist der Treiber usbip-win2 installiert?': 'Windows does not see the virtual controller. Is the usbip-win2 driver installed?',
  'Controller nicht erkannt': 'Controller not recognised', 'Controller nicht gefunden': 'Controller not found', 'Controller lässt sich nicht lesen': 'The controller cannot be read',
  'Als Xbox-Controller ausgeben': 'Show it as an Xbox controller',
  'Das Spiel unterstützt deinen Controller direkt': 'The game supports your controller directly',
  'Steam übersetzt deinen Controller. Das Spiel zeigt trotzdem Xbox-Tasten': 'Steam translates your controller. The game still shows Xbox buttons',
  'Das Spiel kennt nur Xbox-Controller. Füge es in Steam als fremdes Spiel hinzu und starte es dort, dann übersetzt Steam': 'The game only knows Xbox controllers. Add it to Steam as a non-Steam game and start it there, then Steam translates',
  '{} gibt es gerade kostenlos': '{} is free right now', 'und {} weitere': 'and {} more', 'Alle ansehen': 'See all', 'Ansehen': 'View', 'Ausblenden': 'Hide', 'Unbekannte Errungenschaft': 'Unknown achievement',
  'Alle anzeigen': 'Show all', '{} wird gestartet …': 'Starting {} …',
  // properties
  'Startoptionen': 'Launch options', 'Genre und Merkmale': 'Genres and features', 'Bilder und Name aus dem Netz': 'Pictures and name from the web', 'Spielname für die Suche': 'Game name to search for', 'Online suchen': 'Search online',
  'Gesucht wird bei Steam und in freien Sammlungen für Konsolenspiele. Mit einem kostenlosen Key von SteamGridDB gibt es mehr Auswahl.': 'Searches Steam and free collections for console games. A free key from SteamGridDB gives you more to choose from.',
  'Key eintragen': 'Enter key', 'Andere Treffer': 'Other results', 'Name und alle Bilder': 'Name and all pictures', 'Bildart': 'Kind of picture', 'Symbol': 'Icon', 'Eigene Datei:': 'Own file:',
  'Aus Bibliothek entfernen': 'Remove from library', 'Lade Bilder …': 'Loading pictures …', 'Lade Bild …': 'Loading picture …', '{}: nichts gefunden.': '{}: nothing found.',
  'Cover-Sammlung': 'Cover collection', 'Bitte den richtigen Treffer wählen.': 'Please choose the right result.', 'Kein Treffer. Namen ändern oder eigene Datei wählen.': 'No result. Change the name or choose your own file.', 'Suche …': 'Searching …', 'Bild': 'Picture',
  // emulators
  'Emulator und Spieleordner einmal wählen, danach findet Vapor die Spiele selbst. Spiele, BIOS und Schlüssel bringst du mit.': 'Choose the emulator and game folder once, then Vapor finds the games itself. You bring the games, BIOS and keys.',
  'Emulator einrichten': 'Set up emulator', 'Auswählen': 'Choose', 'Startbefehl, {rom} steht für die Spieldatei': 'Launch command, {rom} stands for the game file', 'Speichern und suchen': 'Save and search',
  '.exe hinzufügen': 'Add .exe', 'Ordner neu durchsuchen': 'Search folders again',
  '{} ändern': 'Change {}', '{} übernommen.': '{} applied.', 'Emulator entfernt': 'Emulator removed', 'Entfernen': 'Remove', 'Die Einträge verschwinden aus der Bibliothek. Die Spieldateien bleiben.': 'The entries disappear from the library. The game files stay.', '1 Spiel': '1 game',
  '1 neues Spiel gefunden.': '1 new game found.', '{} neue Spiele gefunden.': '{} new games found.', 'Keine neuen Spiele gefunden.': 'No new games found.', 'Anderer Emulator': 'Other emulator', 'Bitte Programm und Spieleordner auswählen': 'Please choose a program and a game folder', 'Suche Spiele …': 'Searching for games …',
  // storage
  'Speicherplatz': 'Disk space', 'Gerade ist ein anderes Spiel dran, Fortschritt steht unten.': 'Another game is being worked on, the progress is shown below.',
  '{} ist fertig, kleiner geht es nicht': '{} is done, it does not get any smaller', '{} ist fertig: {} gespart': '{} is done: {} saved', '{} gespart': '{} saved', 'Auf Disketten wäre das ein Stapel von {} Metern': 'On floppy disks that would be a pile {} metres high',
  'Restzeit wird berechnet': 'Working out the time left', 'noch etwa {} Sekunden': 'about {} seconds left', 'noch etwa {} Min.': 'about {} min left', '{} MB/s auf dem Laufwerk': '{} MB/s on the drive',
  'noch etwa {} Std. {} Min.': 'about {} h {} min left', 'Alle Spiele jetzt verkleinern': 'Make all games smaller now', 'Eins nach dem anderen, nur wo es sich lohnt. Startest du ein Spiel, macht Vapor Pause und danach von selbst weiter': 'One after the other, only where it pays off. If you start a game, Vapor pauses and then carries on by itself',
  'Starten': 'Start', 'Spiele verkleinern': 'Making games smaller', 'Spiel {} von {}': 'Game {} of {}', 'Sucht Spiele, bei denen es sich lohnt': 'Looking for games where it pays off', 'Pause, geht nach dem Spielen weiter': 'Paused, carries on after you have played', 'Hört nach dieser Datei auf': 'Stops after this file',
  'Was schon kleiner ist, bleibt so': 'What is already smaller stays that way', 'Kein Spiel lässt sich noch lohnend verkleinern': 'There is no game left where it pays off', 'Nicht alle Dateien geschafft: {}': 'Not all files could be done: {}',
  'Spiele automatisch verkleinern': 'Make games smaller automatically', 'Nur wenn es sich lohnt und gerade nichts läuft. Windows speichert die Dateien kleiner, gelöscht wird nichts': 'Only if it pays off and nothing is running. Windows stores the files in less space, nothing gets deleted',
  '{} gespart bei 1 Spiel': '{} saved on 1 game', '{} gespart bei {} Spielen': '{} saved on {} games', 'Automatisch verkleinert: {} gespart': 'Made smaller automatically: {} saved',
  'Noch nie gespielt': 'Never played', 'Seit {} Monaten nicht gespielt': 'Not played for {} months',
  '{} belegt statt {}': '{} used instead of {}', '{} belegt': '{} used', 'Vapor kann hier Platz sparen, muss dafür aber wissen, in welchem Ordner das Spiel liegt.': 'Vapor can save space here, but needs to know which folder the game is in.',
  'Spielordner festlegen': 'Set game folder', 'Eingepackt: {} statt {}': 'Packed: {} instead of {}', 'Danach wieder spielbar. Braucht {} freien Platz.': 'Playable again afterwards. Needs {} of free space.',
  'Liegt auf einer anderen Platte, {}': 'On another drive, {}', 'Liegt auf einer anderen Platte, die gerade nicht angeschlossen ist': 'On another drive that is not connected right now',
  'Zurücklegen': 'Move back', 'Kommt zurück an den alten Platz.': 'Goes back to its old place.', ' Spart etwa {}.': ' Saves about {}.', 'Wieder verkleinern': 'Make smaller again', 'Spiel verkleinern': 'Make smaller', 'Volle Größe': 'Full size',
  'Ein Update hat das Spiel wieder größer gemacht.{}': 'An update made the game bigger again.{}', 'Windows speichert die Dateien kleiner. Du spielst ganz normal weiter.{}': 'Windows stores the files in less space. You keep playing as usual.{}', ' Lohnt sich hier kaum.': ' Hardly worth it here.',
  'Speichert die Dateien wieder in voller Größe.': 'Stores the files in full size again.', 'Auf andere Platte': 'To another drive', 'Zieht das Spiel um. Bleibt spielbar, lädt auf einer langsamen Platte länger.': 'Moves the game. It stays playable, but loads longer from a slow drive.', 'Ordner auf einer anderen Platte wählen': 'Choose a folder on another drive',
  'Einpacken': 'Pack', 'Für Spiele, die du lange nicht spielst. Wird so klein wie möglich, muss vor dem Spielen aber erst entpackt werden.': 'For games you will not play for a while. As small as possible, but has to be unpacked before playing.', 'Ordner für das eingepackte Spiel wählen': 'Choose a folder for the packed game', 'Ordner des Spiels wählen': 'Choose the folder of the game',
  // holding to delete, release, stack of cards, settings
  'Gedrückt halten': 'Keep holding',
  'In den letzten 14 Tagen gespielt': 'Played in the last 14 days',
  '{} installieren auf': 'Install {} on',
  'Erschienen': 'Released',
  'Vor 1 Jahr erschienen': 'Released 1 year ago',
  'Vor {} Jahren erschienen': 'Released {} years ago',
  'Karte nach links weglegen': 'Throw the card to the left',
  'Karte nach rechts weglegen': 'Throw the card to the right',
  'Keine Idee? Zieh dir hier ein Spiel vom Stapel': 'No idea? Draw a game from the stack here',
  'Möchtest du ein Theme?': 'Would you like a theme?',
  'Es färbt Vapor und bringt eine kleine Pixelwelt mit. Ändern geht jederzeit in den Einstellungen.': 'It colours Vapor and brings a small pixel world. You can change it in the settings at any time.',
  'Themes ansehen': 'Show themes',
  'Ohne Theme': 'No theme',
  'Kein Theme, grau und grün': 'No theme, grey and green',
  'Keins': 'None',
  'Dabei minimiert bleiben': 'Stay minimised then',
  'Für Spiele ohne Launcher, ein Unterordner pro Spiel': 'For games without a launcher, one subfolder per game',
  'Vergessen': 'Forget',
  'DualSense und DualShock 4': 'DualSense and DualShock 4',
  'Geht nur mit Sonys Programm': 'Only works with Sony’s program',
  'Programm holen': 'Get the program',
  'Schönere Cover': 'Nicer covers',
  'Key löschen': 'Delete key',
  'So bekommst du den kostenlosen Key': 'How to get the free key',
  'und mit Steam anmelden': 'and sign in with Steam',
  'Noch einmal „Seite öffnen“, dann „Generate API Key“': '“Open page” once more, then “Generate API Key”',
  'Key kopieren und hier einfügen': 'Copy the key and paste it here',
  'Key einfügen': 'Paste the key',
  'Ohne Ordnerpfade und deinen Namen. Abschicken tust du dort': 'Without folder paths and your name. You send it there',
  // messages of the backend
  'Antwort zu groß': 'Answer too big', 'Archiv ist beschädigt oder nicht lesbar: {}': 'The archive is damaged or cannot be read: {}', 'Archiv ist unvollständig': 'The archive is incomplete', 'Archiv stimmt nicht mit dem Original überein: {}': 'The archive differs from the original: {}',
  'Bei emulierten Spielen ist das nicht möglich.': 'Not possible for emulated games.', 'Bild zu groß': 'Picture too big', 'Bitte das Spiel zuerst entpacken oder zurücklegen.': 'Please unpack or move back the game first.', 'Bitte eine vorhandene .exe wählen': 'Please choose an existing .exe',
  'Bitte einen Ordner auf einer anderen Platte wählen.': 'Please choose a folder on another drive.', 'Bitte erst Steam ganz beenden (Steam, Beenden).': 'Please quit Steam completely first (Steam, Exit).', 'Bitte kurz sagen, was nicht geht': 'Please say briefly what does not work',
  'Das Programm des Spiels liegt nicht in diesem Ordner.': 'The program of the game is not in this folder.', 'Das Spiel hat sich währenddessen geändert. Bitte noch einmal versuchen.': 'The game changed in the meantime. Please try again.', 'Das Spiel ist eingepackt oder wird gerade bearbeitet. Bitte erst entpacken.': 'The game is packed or being worked on. Please unpack it first.',
  'Das Spiel liegt schon an seinem Platz.': 'The game is already in its place.', 'Das Spiel läuft gerade.': 'The game is running.', 'Das Spiel läuft schon': 'The game is already running', 'Der Emulator dieses Spiels ist nicht mehr eingerichtet': 'The emulator of this game is no longer set up',
  'Der Name braucht 1 bis {} Zeichen': 'The name needs 1 to {} characters', 'Der Spielordner ist in Benutzung oder gesperrt: {}': 'The game folder is in use or locked: {}', 'Der Text ist zu lang, bitte kürzen. Mehr passt danach auf der Seite von GitHub hinein.': 'The text is too long, please shorten it. There is room for more on the GitHub page.',
  'Der Zielordner liegt im Spielordner.': 'The target folder is inside the game folder.', 'Die Verknüpfung funktioniert nicht.': 'The link does not work.', 'Dieses Programm ist schon in der Bibliothek': 'This program is already in the library', 'Emulator nicht gefunden': 'Emulator not found', 'Emulator nicht gefunden: {}': 'Emulator not found: {}',
  'Es läuft schon ein Speicher-Vorgang. Bitte warten.': 'Another storage job is running. Please wait.', 'Fertig, aber {} ließ sich nicht löschen: {}. Bitte von Hand löschen.': 'Done, but {} could not be deleted: {}. Please delete it by hand.', 'Für diesen Ordner ist das nicht möglich.': 'Not possible for this folder.',
  'In den Startoptionen fehlt {rom}': '{rom} is missing in the launch options', 'Kein Fenster': 'No window', 'Kein SteamGridDB-Key': 'No SteamGridDB key', 'Kein Zielordner gewählt': 'No target folder chosen', 'Keine Bilder gefunden, bitte eigene Datei wählen': 'No pictures found, please choose your own file', 'Keine Seite offen': 'No page open',
  'Keine Verbindung zu den Nachrichtenquellen': 'No connection to the news sources', 'Keine öffentliche Version auf GitHub gefunden': 'No public version found on GitHub', 'Kopie stimmt nicht: {}': 'The copy is not correct: {}', 'Laufwerk nicht gefunden': 'Drive not found', 'Link nicht erlaubt': 'Link not allowed',
  'Name fehlt': 'The name is missing', 'Name oder Konsole fehlt': 'The name or console is missing', 'Nur PNG, JPG oder WebP': 'Only PNG, JPG or WebP', 'Nur Steam-Spiele lassen sich so installieren': 'Only Steam games can be installed this way', 'Nur https': 'Only https',
  'Ordner kann nicht festgelegt werden': 'The folder cannot be set', 'Ordner nicht gefunden: {}': 'Folder not found: {}', 'Verkleinern geht nur auf NTFS-Platten.': 'Making games smaller only works on NTFS drives.', 'Spiel ist nicht installiert': 'The game is not installed', 'Spiel nicht gefunden': 'Game not found', 'Spieldatei nicht gefunden': 'Game file not found', 'Spieldatei nicht gefunden: {}': 'Game file not found: {}', 'Spieleordner nicht gefunden': 'Game folder not found',
  'Start fehlgeschlagen: {}': 'Could not start: {}', 'Steam ließ sich nicht öffnen: {}': 'Steam could not be opened: {}', 'Steam wurde nicht gefunden': 'Steam was not found', 'SteamGridDB ist gerade nicht erreichbar': 'SteamGridDB cannot be reached right now', 'SteamGridDB kennt diesen Key nicht': 'SteamGridDB does not know this key', 'Treffer nicht gefunden, bitte neu suchen': 'Result not found, please search again',
  'Unbekannte Art von Spiel': 'Unknown kind of game', 'Unbekannte Bildart': 'Unknown kind of picture', 'Unbekannte Bildquelle': 'Unknown picture source', 'Unbekanntes Merkmal': 'Unknown feature', 'Unerwartete Antwort von Steam': 'Unexpected answer from Steam', 'Unerwarteter Eintrag im Archiv': 'Unexpected entry in the archive', 'Ungültiger Ordner': 'Invalid folder',
  'Verknüpfter Ordner im Spiel: {}': 'Linked folder inside the game: {}', 'Verknüpfung nicht möglich: {}': 'Could not create the link: {}', 'Windows konnte nicht alle Dateien bearbeiten (fehlende Rechte oder Dateien in Benutzung).': 'Windows could not process all files (missing rights or files in use).', 'Zielordner nicht gefunden': 'Target folder not found',
  'Zu wenig Platz auf {}: {} GB nötig, {} GB frei': 'Not enough space on {}: {} GB needed, {} GB free', '{} Das Spiel liegt in {}: {}': '{} The game is in {}: {}', '{} Der Spielordner heißt jetzt {}: {}': '{} The game folder is now called {}: {}', '{} {} fehlt, Kopie: {}: {}': '{} {} is missing, copy: {}: {}',
  '{} gibt es schon': '{} already exists', '{} nicht gefunden': '{} not found', '{} nicht gefunden. Ist die Platte angeschlossen?': '{} not found. Is the drive connected?',
  'Packe': 'Packing', 'Entpacke': 'Unpacking', 'Kopiere': 'Copying', 'Prüfe': 'Checking', 'Mache kleiner': 'Making it smaller', 'Stelle volle Größe her': 'Restoring full size',
  // 0.6.0: drive bar, news filter, finds on this PC
  'Einrichten': 'Set up', 'Hinzufügen': 'Add', '{} von {} frei': '{} of {} free', 'Spiele in Vapor': 'Games in Vapor', 'Wird beim Verkleinern frei': 'Freed by making it smaller', 'Programme': 'Programs', 'Alles andere': 'Everything else', 'Frei': 'Free',
  'Nach dem Verkleinern wären {} frei': '{} would be free after making it smaller', '{} Spiele, am größten: {}': '{} games, the largest: {}', 'Installierte Programme, ohne die Spiele in Vapor': 'Installed programs, without the games in Vapor', 'Eigene Dateien, Windows und Spiele, die Vapor nicht kennt': 'Your files, Windows and games Vapor does not know', '{} % vom Laufwerk': '{}% of the drive',
  'Quellen': 'Sources', 'Filter': 'Filter', 'Meldungen über KI': 'News about AI', 'ohne KI': 'no AI', 'Magazine sind hier nur dabei, wenn sie von KI geschriebene Artikel öffentlich ausschließen': 'Magazines are only listed here if they publicly rule out articles written by AI',
  'Preis im Blick': 'Watch a price', 'Spiel suchen': 'Search for a game', 'Vapor sagt über der Bibliothek Bescheid, sobald es bei Steam im Angebot ist': 'Vapor tells you above the library as soon as it is on sale at Steam', '{} nicht mehr beobachten': 'Stop watching {}', 'Nichts gefunden': 'Nothing found', 'Von dir beobachtet': 'Watched by you', '{} ist gerade im Angebot': '{} is on sale right now',
  'Key-Händler, nicht vom Hersteller': 'Key resellers, not the makers', 'Emulatoren und Recomps': 'Emulators and recomps', 'Vapor findet sie auf deinem PC meist von selbst': 'Vapor usually finds them on your PC by itself', 'Auf deinem PC gefunden': 'Found on your PC', '{} auf deinem PC gefunden': '{} found on your PC',
  'PC-Port oder Recomp': 'PC port or recomp', 'PC-Ports und Recomps': 'PC ports and recomps', 'Konsolenspiele, die als Windows-Programm neu gebaut wurden, zum Beispiel mit AnyPS5. Sie laufen ohne Emulator.': 'Console games rebuilt as Windows programs, for example with AnyPS5. They run without an emulator.',
};

/** t`${n} Spiele`: the text in the chosen language. */
const t = (parts, ...values) => {
  const key = parts.join('{}');
  let i = 0;
  return (LANG === 'en' && EN[key] || key).replaceAll('{}', () => values[i++]);
};

/** A finished German text, like an error of the backend. Longest patterns first, a value in it is translated too. */
const patterns = Object.keys(EN).filter(key => key.includes('{}')).sort((a, b) => b.length - a.length)
  .map(key => [new RegExp(`^${key.replace(/[.*+?^$()|[\]\\]/g, '\\$&').replaceAll('{}', '(.+?)')}$`, 's'), key]);
function tr(text) {
  if (LANG !== 'en') return text;
  if (Object.hasOwn(EN, text)) return EN[text];
  for (const [pattern, key] of patterns) {
    const found = pattern.exec(text);
    if (found) return t(key.split('{}'), ...found.slice(1).map(tr));
  }
  return text;
}

// The texts written in index.html.
if (LANG === 'en') {
  const walker = document.createTreeWalker(document.documentElement, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const node = walker.currentNode;
    const text = node.data.trim();
    if (EN[text]) node.data = node.data.replace(text, () => EN[text]);
  }
  for (const node of document.querySelectorAll('[title], [aria-label], [placeholder]')) {
    for (const name of ['title', 'aria-label', 'placeholder']) {
      const text = EN[node.getAttribute(name)];
      if (text) node.setAttribute(name, text);
    }
  }
}
