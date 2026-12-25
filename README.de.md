<img src="docs/overview.jpg" alt="Vapor: Bibliothek, Spielseite, Spieltipp, Angebote, Spielerzahlen, Controller, Speicherplatz und Themes">

# Vapor

Ein leichter Spiele-Launcher für Windows. Steam, Epic, GOG, Emulatoren und eigene `.exe`-Spiele stehen in einer Bibliothek, du suchst also nicht mehr in fünf Launchern. Kostenlos, Open Source, ohne Vapor-Konto und ohne Tracking.

> **Das ist eine Beta (0.5.7).** Es ist die erste Version für den Alltag, mit Fehlern musst du aber noch rechnen. Geht etwas schief, [sag bitte Bescheid](https://github.com/bimonator/vapor/issues).

**[Vapor herunterladen](https://github.com/bimonator/vapor/releases/latest)** · [English](README.md)

## Loslegen

1. Öffne die [Download-Seite](https://github.com/bimonator/vapor/releases/latest) und klicke auf die Datei, die auf `windows-x64.zip` endet.
2. Klicke die Datei mit rechts an und wähle **Alle extrahieren**. Aus dem Zip heraus startet Vapor nicht.
3. Öffne den neuen Ordner und starte **Vapor.exe** mit einem Doppelklick. Die anderen Dateien müssen daneben liegen bleiben.
4. Beim ersten Mal zeigt Windows eine blaue Warnung. Klicke auf **Weitere Informationen**, dann auf **Trotzdem ausführen**.

Das war es. Installiert wird nichts, und Spiele von Steam und anderen Launchern tauchen von allein auf.

**Warum die Warnung?** Die zeigt Windows bei jedem Programm ohne gekaufte Signatur. Der ganze Quellcode von Vapor liegt auf dieser Seite, und jeder Release nennt eine Prüfsumme. Damit lässt sich prüfen, ob deine Datei das Original ist. Blockiert Windows Vapor ganz ohne **Trotzdem ausführen**, ist Smart App Control an. Lass es an, dafür lohnt sich das Abschalten nicht.

### Epic Games und GOG

1. Klicke oben rechts auf das Zahnrad und geh zu **Konten**.
2. Klicke auf **Anmelden**. Es öffnet sich die echte Seite des Shops, dein Passwort sieht Vapor nie.
3. Deine Spiele erscheinen in der Bibliothek. Wähle eins aus, klicke auf **Installieren** und such dir einen Ordner aus.

Den Epic Games Launcher oder GOG Galaxy brauchst du dafür nicht. Klickst du beim Laden noch einmal auf den Knopf, kannst du anhalten oder abbrechen. Zum Löschen öffnest du beim Spiel das Menü **⋯** und wählst **Deinstallieren**. Mods und Spielstände im Spielordner sind dann auch weg. Lass Vapor offen, solange ein Spiel lädt.

Dieser Teil ist neu und noch nicht mit vielen Spielen erprobt. Lädt eins nicht, [sag bitte Bescheid](https://github.com/bimonator/vapor/issues). Einige Spiele wie VALORANT gibt es nur über den Launcher ihres Herstellers. Vapor sagt dir dann Bescheid.

### Steam

Steam selbst muss installiert sein. Vapor findet deine Spiele, startet sie und gibt Installationen an Steam weiter.

### Vapor aktualisieren oder entfernen

Gibt es eine neue Version, leuchtet oben ein Knopf mit ihrer Nummer, zum Beispiel **0.5.8 laden**. Ein Klick, und Vapor lädt das Update, prüft es und startet neu. Bibliothek, Keys, Konten und Einstellungen bleiben. Das geht ab 0.5.7. Ältere Versionen brauchen einmal noch das neue Zip: Vapor schließen und den alten Ordner ersetzen. Zum Entfernen schaltest du in den Einstellungen **Mit Windows starten** aus und löschst dann den Vapor-Ordner und die beiden Ordner `com.gamelauncher.app` in `%APPDATA%` und `%LOCALAPPDATA%`. Installierte Spiele bleiben auf dem PC.

## Schont deinen PC

Vapor braucht wenig, damit deine Spiele den Rest bekommen. Gemessen mit 141 Spielen auf einem Windows-11-PC, alle Prozesse zusammen:

| | Arbeitsspeicher |
|---|---|
| In Benutzung, beim Scrollen durch die Bibliothek | etwa 160 MB |
| Offen, aber gerade nicht benutzt | etwa 100 MB, fast 0 % CPU |

Hinter einem Spiel stehen alle Animationen still, und Vapor gibt Speicher zurück. Schließt du es, läuft nichts weiter. Bilder liegen als kleine Kopien bereit, und Seiten, die du schon offen hattest, zeigen sofort den letzten Stand, während Vapor nach Neuem schaut.

## Aus Versehen etwas entfernt?

- **Aus Bibliothek entfernen** blendet ein Spiel nur aus. Die Dateien bleiben, und unter **Einstellungen > Entfernte Spiele** holst du es samt Spielzeit zurück.
- **Deinstallieren** löscht den Spielordner wirklich. Das gibt es nur bei Spielen, die Vapor selbst installiert hat.
- Rote Knöpfe musst du kurz gedrückt halten. Ein Fehlklick macht also nichts.

## Sind meine Daten sicher?

- **Kein Passwort in Vapor.** Du meldest dich auf der Seite von Epic oder GOG an. Vapor bekommt nur einen Schlüssel für dein Konto, und beim Abmelden wird er gelöscht.
- **Alles bleibt auf deinem PC.** Der Schlüssel ist über Windows verschlüsselt und gilt nur für deinen Windows-Benutzer. Vapor hat keinen Server und sammelt nichts.
- **Eine Ausnahme:** Solange ein Spiel lädt oder ein Epic-Spiel startet, braucht das Hilfsprogramm den Schlüssel in einer lesbaren Datei. Vapor löscht sie direkt danach.
- **Jeder kann nachsehen.** Der ganze Code liegt in diesem Repository. Perfekt sicher ist kein Programm. Findest du eine Lücke, melde sie bitte [vertraulich](https://github.com/bimonator/vapor/security/advisories/new).

Vapor fragt andere Server direkt ab: Steam, Epic, GOG, CheapShark, GamerPower, SteamGridDB (nur mit deinem eigenen Schlüssel), Cover-Sammlungen und die News-Quellen. Die sehen deine IP-Adresse, wie bei jeder Website. Die Schnittstellen der Shops sind nicht offiziell und können ausfallen.

## Mitmachen

Vapor darf jeder nutzen, lesen und verändern. Du hast einen Fehler gefunden, eine Idee, oder etwas Ungetestetes ausprobiert? [Schreib ein Issue](https://github.com/bimonator/vapor/issues), gern auf Deutsch. Programmieren musst du dafür nicht können.

Was noch niemand echt getestet hat, steht unter [State](README.md#state). Wie man Vapor selbst baut, steht in der [englischen README](README.md#build-it-yourself), und wo was im Code liegt, in [CONTRIBUTING.md](CONTRIBUTING.md).

## Lizenz und Haftung

Copyright (C) 2026 bimonator. [GPL-3.0](LICENSE): nutzen, ändern und weitergeben erlaubt, solange es beim Weitergeben offen bleibt.

Vapor kommt ohne Garantie, du nutzt es auf eigene Gefahr (Abschnitte 15 und 16 der Lizenz). Spiele bringt es nicht mit. Welche du hinzufügst und woher sie stammen, liegt in deiner Verantwortung.

Vapor gehört nicht zu Valve, Epic Games, GOG oder den anderen genannten Firmen. Namen und Bilder der Spiele gehören ihren Eigentümern.
