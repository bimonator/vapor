<img src="docs/overview.jpg" alt="Vapor: library, game page, picks, deals, player graph, controller, disk space and themes">

# Vapor

A lightweight game launcher for Windows. Steam, Epic, GOG, emulators and your own `.exe` games stand in one library, so you no longer search through five launchers. Free, open source, no Vapor account, no tracking.

> **This is a beta.** It is meant for everyday use, but errors are still likely. If something goes wrong, please [tell us](https://github.com/bimonator/vapor/issues).

**[Download Vapor](https://github.com/bimonator/vapor/releases/latest/download/Vapor-Setup.exe)**

**English** · [Deutsch](#deutsch) · [Português](#português) · [Español](#español) · [Italiano](#italiano)

## Get started

1. Download **[Vapor-Setup.exe](https://github.com/bimonator/vapor/releases/latest/download/Vapor-Setup.exe)** and open it. If your browser says the file is rarely downloaded, choose to keep it.
2. Windows shows a blue warning. Click **More info**, then **Run anyway**.
3. Click **Next** until it is done. You can pick another folder on the way, but you do not have to.

That is all. Vapor starts, and from now on you find it on the desktop and in the Start menu. Games from Steam and other launchers show up by themselves.

**Why the warning?** Windows shows it for every program without a paid signature. The whole source code of Vapor is on this page, and GitHub shows a checksum (SHA-256) for every download, so you can check that your file is the original. If Windows blocks Vapor without a **Run anyway**, Smart App Control is on. Leave it on, Vapor is not worth turning it off.

### Epic Games and GOG

1. Click the gear at the top right and go to **Accounts**.
2. Click **Sign in**. The page that opens is the shop's own, Vapor never sees your password.
3. Your games appear in the library. Pick one, click **Install** and choose a folder.

You do not need the Epic Games Launcher or GOG Galaxy for this. Click the button again while it loads to pause or cancel. To delete a game, open its **⋯** menu and choose **Uninstall**. Mods and saves inside the game folder go with it. Keep Vapor open while a game loads.

This part is new and has not seen many games yet. If one does not load, please [tell us](https://github.com/bimonator/vapor/issues). A few games, like VALORANT, only come through their maker's launcher. Vapor tells you when that is the case.

### Steam

Steam itself has to be installed. Vapor finds your games, starts them, and hands installs to Steam.

### Update or remove Vapor

When there is a new version, a button lights up at the top with its number, for example **Get 0.6.0**. One click, and Vapor loads the update, checks it and restarts. Library, keys, accounts and settings stay.

**You still have Vapor from a zip (0.5.7 or older)?** Run `Vapor-Setup.exe` once and delete the old folder afterwards. Your library stays.

To remove Vapor, open **Settings > Apps** in Windows and uninstall it like any other program. Installed games stay on your PC, and so does your library in case you come back. To delete that too, remove both folders named `com.gamelauncher.app`, in `%APPDATA%` and in `%LOCALAPPDATA%`.

## Light on your PC

Vapor needs little, so your games get the rest. Measured with 141 games on one Windows 11 PC, all its processes together:

| | Memory |
|---|---|
| In use, scrolling through the library | about 160 MB |
| Open, but nobody touches it | about 100 MB, close to 0% CPU |

Behind a game all animations stop and Vapor gives memory back. Once you close it, nothing keeps running. Pictures are kept as small copies, and pages you have seen show their last state at once while Vapor looks for news.

## In a game

- **F12** takes a screenshot. It lands in **Pictures > Vapor**, and the game's page in Vapor shows the latest ones. In Steam games Steam takes it, Vapor only shows it.
- **Alt + R** shows small numbers over the game: FPS, graphics card, processor and memory. Press it again and they are gone. Vapor measures only while you see them. For the FPS, Windows wants your permission once, under **Settings > In the game**. You can change the key or switch this off there too.
- **Stop** next to the play button ends a running game. Save first.

Both need a game in a window or in borderless full screen to be visible. In a game that runs as administrator the keys may not work.

## Removed something by accident?

- **Hide** in a game's right-click menu moves it to **Hidden games** at the bottom of the list. **Unhide** brings it back.
- **Remove from library**, under **Properties**, takes a game out of the list. Its files stay, and **Settings > Removed games** brings it back with its play time.
- **Uninstall** really removes the game. A folder from your own game folder goes to the recycle bin, a game that Vapor installed is deleted. Steam, Epic, GOG and Windows remove what they installed.
- Red buttons have to be held for a moment, so a slip does nothing.

## Is my data safe?

- **No password in Vapor.** You sign in on the page of Epic or GOG. Vapor only gets a key for your account, and signing out deletes it.
- **It stays on your PC.** The key is encrypted by Windows and works only for your Windows user. Vapor has no server and collects nothing.
- **One exception to know:** while a game downloads, or while an Epic game starts, the helper program needs the key in a readable file. Vapor deletes it right after.
- **Everyone can check.** All of it is in this repository. No program is perfectly safe, so if you find a hole, please report it [privately](https://github.com/bimonator/vapor/security/advisories/new).

Vapor asks other servers directly: Steam, Epic, GOG, CheapShark, GamerPower, SteamGridDB (only with your own key), cover collections and the news feeds. They see your IP address, as with any website. Vapor uses the shops' interfaces the way their own launchers do. They are not official and can stop working.

## What it does

- **One library.** Finds installed games from Steam, Epic, GOG, Ubisoft, Rockstar and EA, and watches a folder for games without a launcher. Own categories, filters by genre and feature.
- **Epic and GOG without their launchers.** Sign in on the shop's own page, then install, update, start and uninstall from Vapor. Downloads can be paused and continued.
- **Steam.** Shows owned games that are not installed, starts installs through Steam, shows achievements and play time.
- **Game page.** Patch notes, achievements, player count and price history, links to guides and wikis.
- **In a game.** Screenshots with F12, FPS and temperature with Alt + R, and a button that ends a running game.
- **Disk space.** Compress a game with Windows' own compression, by hand or automatically, move it to another drive, or pack it away until you play it again. A bar shows how full the drive is, what games and programs take, and what would be free afterwards.
- **Controllers.** Shows the right button symbols, sets light and triggers of a DualSense, and can show a PlayStation controller to a game as an Xbox one.
- **News and deals.** Free games, offers from shops and authorised resellers, articles from game magazines. Pick your sources, hide news about AI, and let Vapor tell you when a game you watch is on sale.
- **Emulators and recomps.** Vapor finds common emulators and recompiled console games on your PC. Choose the folder of your games once, they then stand next to all others with their covers.
- **Picks** when you cannot decide, six pixel art themes, German and English.

## Build it yourself

You need Windows 10 or 11 with WebView2 (part of Windows 11), [Rust](https://rustup.rs) and a GCC for Windows:

```powershell
winget install BrechtSanders.WinLibs.POSIX.UCRT
```

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
```

Then, in the project folder:

```powershell
cargo +stable-x86_64-pc-windows-gnu build --release --features tauri/custom-protocol
```

This takes a few minutes. Start `target\release\game-launcher.exe`, and keep `WebView2Loader.dll` from the same folder next to it.

Some features use separate programs. Put them into a folder `tools` next to the exe if you want them, everything else works without:

| Feature | File |
|---|---|
| Install from Epic | [`legendary.exe`](https://github.com/legendary-gl/legendary/releases) |
| Install from GOG | [`gogdl.exe`](https://github.com/Heroic-Games-Launcher/heroic-gogdl/releases) |
| FPS over the game | [`presentmon.exe`](https://github.com/GameTechDev/PresentMon/releases) |
| PlayStation controller as Xbox | [`viiper.exe`](https://github.com/Alia5/VIIPER/releases), and [HidHide](https://github.com/nefarius/HidHide) and [usbip-win2](https://github.com/vadimgrn/usbip-win2) installed |

The downloads have longer names, rename them to the ones above. Versions and checksums are in [THIRD_PARTY.md](THIRD_PARTY.md).

## Join in

Vapor is free for everyone to use, read and change. Found a bug, have an idea, or tested something from the list below? [Open an issue](https://github.com/bimonator/vapor/issues), in English or German. You do not have to be able to code.

Rust with [Tauri](https://tauri.app) at the back, plain HTML, CSS and JavaScript at the front. No framework, no npm, no bundler: change a file, build, done. [CONTRIBUTING.md](CONTRIBUTING.md) shows where what is and which traps we already fell into.

## State

Vapor is in beta. So far it has run on one PC, with Steam games and an Epic account. Not yet tried for real:

- installing a Steam game from Vapor, and moving or packing away large games
- a full game download from Epic or GOG, and signing in to GOG
- counting FPS, stopping a game that runs as administrator, and uninstalling through Steam, Epic or GOG
- a physical controller: light, triggers and the Xbox translation
- emulators, and importing installed games from Ubisoft, Rockstar and EA

If you try one of these, please tell us in an issue how it went.

## License and liability

Copyright (C) 2026 bimonator. [GPL-3.0](LICENSE): use it, change it, share it, and keep it open when you share it.

Vapor comes without any warranty, and you use it at your own risk (sections 15 and 16 of the license). It brings no games along. Which games you add and where they come from is your own responsibility.

Vapor has nothing to do with Valve, Epic Games, GOG or the other companies named here. Names and pictures of games belong to their owners. The picture above shows open source games, with sample numbers in the panels on the right.

---

# Deutsch

Ein leichter Spiele-Launcher für Windows. Steam, Epic, GOG, Emulatoren und eigene `.exe`-Spiele stehen in einer Bibliothek, du suchst also nicht mehr in fünf Launchern. Kostenlos, Open Source, ohne Vapor-Konto und ohne Tracking.

> **Das ist eine Beta.** Sie ist für den Alltag gedacht, mit Fehlern musst du aber noch rechnen. Geht etwas schief, [sag bitte Bescheid](https://github.com/bimonator/vapor/issues).

**[Vapor herunterladen](https://github.com/bimonator/vapor/releases/latest/download/Vapor-Setup.exe)**

## Loslegen

1. Lade **[Vapor-Setup.exe](https://github.com/bimonator/vapor/releases/latest/download/Vapor-Setup.exe)** herunter und öffne sie. Sagt dein Browser, dass die Datei selten geladen wird, wähle **Behalten**.
2. Windows zeigt eine blaue Warnung. Klicke auf **Weitere Informationen**, dann auf **Trotzdem ausführen**.
3. Klicke auf **Weiter**, bis alles fertig ist. Unterwegs kannst du einen anderen Ordner wählen, musst du aber nicht.

Das war es. Vapor startet, und ab jetzt findest du es auf dem Desktop und im Startmenü. Spiele von Steam und anderen Launchern tauchen von allein auf.

**Warum die Warnung?** Die zeigt Windows bei jedem Programm ohne gekaufte Signatur. Der ganze Quellcode von Vapor liegt auf dieser Seite, und GitHub zeigt zu jedem Download eine Prüfsumme (SHA-256). Damit lässt sich prüfen, ob deine Datei das Original ist. Blockiert Windows Vapor ganz ohne **Trotzdem ausführen**, ist Smart App Control an. Lass es an, dafür lohnt sich das Abschalten nicht.

### Epic Games und GOG

1. Klicke oben rechts auf das Zahnrad und geh zu **Konten**.
2. Klicke auf **Anmelden**. Es öffnet sich die echte Seite des Shops, dein Passwort sieht Vapor nie.
3. Deine Spiele erscheinen in der Bibliothek. Wähle eins aus, klicke auf **Installieren** und such dir einen Ordner aus.

Den Epic Games Launcher oder GOG Galaxy brauchst du dafür nicht. Klickst du beim Laden noch einmal auf den Knopf, kannst du anhalten oder abbrechen. Zum Löschen öffnest du beim Spiel das Menü **⋯** und wählst **Deinstallieren**. Mods und Spielstände im Spielordner sind dann auch weg. Lass Vapor offen, solange ein Spiel lädt.

Dieser Teil ist neu und noch nicht mit vielen Spielen erprobt. Lädt eins nicht, [sag bitte Bescheid](https://github.com/bimonator/vapor/issues). Einige Spiele wie VALORANT gibt es nur über den Launcher ihres Herstellers. Vapor sagt dir dann Bescheid.

### Steam

Steam selbst muss installiert sein. Vapor findet deine Spiele, startet sie und gibt Installationen an Steam weiter.

### Vapor aktualisieren oder entfernen

Gibt es eine neue Version, leuchtet oben ein Knopf mit ihrer Nummer, zum Beispiel **0.6.0 laden**. Ein Klick, und Vapor lädt das Update, prüft es und startet neu. Bibliothek, Keys, Konten und Einstellungen bleiben.

**Du hast Vapor noch aus einem Zip (0.5.7 oder älter)?** Starte einmal `Vapor-Setup.exe` und lösche danach den alten Ordner. Deine Bibliothek bleibt.

Zum Entfernen öffnest du in Windows **Einstellungen > Apps** und deinstallierst Vapor wie jedes andere Programm. Installierte Spiele bleiben auf dem PC, und auch deine Bibliothek, falls du zurückkommst. Soll sie ebenfalls weg, lösche die beiden Ordner `com.gamelauncher.app` in `%APPDATA%` und `%LOCALAPPDATA%`.

## Schont deinen PC

Vapor braucht wenig, damit deine Spiele den Rest bekommen. Gemessen mit 141 Spielen auf einem Windows-11-PC, alle Prozesse zusammen:

| | Arbeitsspeicher |
|---|---|
| In Benutzung, beim Scrollen durch die Bibliothek | etwa 160 MB |
| Offen, aber gerade nicht benutzt | etwa 100 MB, fast 0 % CPU |

Hinter einem Spiel stehen alle Animationen still, und Vapor gibt Speicher zurück. Schließt du es, läuft nichts weiter. Bilder liegen als kleine Kopien bereit, und Seiten, die du schon offen hattest, zeigen sofort den letzten Stand, während Vapor nach Neuem schaut.

## Im Spiel

- **F12** macht einen Screenshot. Er liegt unter **Bilder > Vapor**, und die Seite des Spiels in Vapor zeigt die letzten. Bei Steam-Spielen macht ihn Steam, Vapor zeigt ihn nur an.
- **Alt + R** zeigt kleine Zahlen über dem Spiel: FPS, Grafikkarte, Prozessor und Speicher. Noch einmal drücken, und sie sind weg. Gemessen wird nur, solange du sie siehst. Für die FPS will Windows einmal deine Erlaubnis, unter **Einstellungen > Im Spiel**. Dort kannst du auch die Taste ändern oder alles abschalten.
- **Beenden** neben dem Spielen-Knopf schließt ein laufendes Spiel. Vorher speichern.

Sichtbar ist beides nur, wenn das Spiel im Fenster oder randlos läuft. In Spielen, die als Administrator laufen, gehen die Tasten vielleicht nicht.

## Aus Versehen etwas entfernt?

- **Verstecken** im Rechtsklick-Menü schiebt ein Spiel unten in der Liste zu **Versteckte Spiele**. **Wieder anzeigen** holt es zurück.
- **Aus Bibliothek entfernen**, unter **Eigenschaften**, nimmt ein Spiel aus der Liste. Die Dateien bleiben, und unter **Einstellungen > Entfernte Spiele** holst du es samt Spielzeit zurück.
- **Deinstallieren** entfernt das Spiel wirklich. Ein Ordner aus deinem Spieleordner kommt in den Papierkorb, ein von Vapor installiertes Spiel wird gelöscht. Steam, Epic, GOG und Windows entfernen, was sie installiert haben.
- Rote Knöpfe musst du kurz gedrückt halten. Ein Fehlklick macht also nichts.

## Sind meine Daten sicher?

- **Kein Passwort in Vapor.** Du meldest dich auf der Seite von Epic oder GOG an. Vapor bekommt nur einen Schlüssel für dein Konto, und beim Abmelden wird er gelöscht.
- **Alles bleibt auf deinem PC.** Der Schlüssel ist über Windows verschlüsselt und gilt nur für deinen Windows-Benutzer. Vapor hat keinen Server und sammelt nichts.
- **Eine Ausnahme:** Solange ein Spiel lädt oder ein Epic-Spiel startet, braucht das Hilfsprogramm den Schlüssel in einer lesbaren Datei. Vapor löscht sie direkt danach.
- **Jeder kann nachsehen.** Der ganze Code liegt in diesem Repository. Perfekt sicher ist kein Programm. Findest du eine Lücke, melde sie bitte [vertraulich](https://github.com/bimonator/vapor/security/advisories/new).

Vapor fragt andere Server direkt ab: Steam, Epic, GOG, CheapShark, GamerPower, SteamGridDB (nur mit deinem eigenen Schlüssel), Cover-Sammlungen und die News-Quellen. Die sehen deine IP-Adresse, wie bei jeder Website. Die Schnittstellen der Shops sind nicht offiziell und können ausfallen.

## Mitmachen

Vapor darf jeder nutzen, lesen und verändern. Du hast einen Fehler gefunden, eine Idee, oder etwas Ungetestetes ausprobiert? [Schreib ein Issue](https://github.com/bimonator/vapor/issues), gern auf Deutsch. Programmieren musst du dafür nicht können.

Was noch niemand echt getestet hat, steht oben unter [State](#state). Wie man Vapor selbst baut, steht unter [Build it yourself](#build-it-yourself), und wo was im Code liegt, in [CONTRIBUTING.md](CONTRIBUTING.md).

## Lizenz und Haftung

Copyright (C) 2026 bimonator. [GPL-3.0](LICENSE): nutzen, ändern und weitergeben erlaubt, solange es beim Weitergeben offen bleibt.

Vapor kommt ohne Garantie, du nutzt es auf eigene Gefahr (Abschnitte 15 und 16 der Lizenz). Spiele bringt es nicht mit. Welche du hinzufügst und woher sie stammen, liegt in deiner Verantwortung.

Vapor gehört nicht zu Valve, Epic Games, GOG oder den anderen genannten Firmen. Namen und Bilder der Spiele gehören ihren Eigentümern.

---

# Português

Um launcher de jogos leve para Windows. Steam, Epic, GOG, emuladores e seus próprios jogos em `.exe` ficam em uma só biblioteca, então você não precisa mais procurar em cinco launchers. Gratuito, de código aberto, sem conta do Vapor e sem rastreamento. O Vapor em si está em inglês e alemão.

> **Esta é uma versão beta.** Ela já serve para o dia a dia, mas ainda pode ter erros. Se algo der errado, [avise a gente](https://github.com/bimonator/vapor/issues).

**[Baixar o Vapor](https://github.com/bimonator/vapor/releases/latest/download/Vapor-Setup.exe)**

## Primeiros passos

1. Baixe o **[Vapor-Setup.exe](https://github.com/bimonator/vapor/releases/latest/download/Vapor-Setup.exe)** e abra o arquivo. Se o navegador disser que ele é pouco baixado, escolha manter.
2. O Windows mostra um aviso azul. Clique em **Mais informações** e depois em **Executar assim mesmo**.
3. Clique em **Avançar** até terminar. No caminho você pode escolher outra pasta, mas não precisa.

É só isso. O Vapor abre, e a partir de agora fica na área de trabalho e no menu Iniciar. Os jogos da Steam e de outros launchers aparecem sozinhos.

**Por que o aviso?** O Windows mostra esse aviso para todo programa sem assinatura paga. Todo o código do Vapor está nesta página, e o GitHub mostra uma soma de verificação (SHA-256) para cada download. Se o Windows bloquear o Vapor sem a opção **Executar assim mesmo**, o Smart App Control está ligado. Deixe ligado, não vale a pena desligar por causa do Vapor.

### Epic Games e GOG

1. Clique na engrenagem no canto superior direito e vá em **Accounts**.
2. Clique em **Sign in**. A página que abre é a da própria loja, o Vapor nunca vê sua senha.
3. Seus jogos aparecem na biblioteca. Escolha um, clique em **Install** e selecione uma pasta.

Você não precisa do Epic Games Launcher nem do GOG Galaxy. Clique de novo no botão durante o download para pausar ou cancelar. Para apagar um jogo, abra o menu **⋯** dele e escolha **Uninstall**. Mods e saves dentro da pasta do jogo também são apagados. Deixe o Vapor aberto enquanto um jogo baixa.

### Steam

A Steam precisa estar instalada. O Vapor encontra seus jogos, inicia eles e passa as instalações para a Steam.

### Atualizar ou remover o Vapor

Quando há uma versão nova, um botão com o número dela acende no topo, por exemplo **Get 0.6.0**. Um clique, e o Vapor baixa a atualização, verifica e reinicia. Biblioteca, chaves, contas e configurações ficam.

**Ainda usa o Vapor de um zip (0.5.7 ou mais antigo)?** Execute o `Vapor-Setup.exe` uma vez e depois apague a pasta antiga. Sua biblioteca fica.

Para remover, abra **Configurações > Aplicativos** no Windows e desinstale o Vapor como qualquer outro programa. Os jogos instalados e a sua biblioteca ficam no PC. Para apagar também a biblioteca, remova as duas pastas `com.gamelauncher.app`, em `%APPDATA%` e em `%LOCALAPPDATA%`.

## Leve para o seu PC

Com 141 jogos em um PC com Windows 11, o Vapor usa cerca de 160 MB de memória em uso e cerca de 100 MB parado, com quase 0% de CPU. Atrás de um jogo, todas as animações param. Depois de fechado, nada continua rodando.

## Durante o jogo

- **F12** tira uma captura de tela. Ela fica em **Imagens > Vapor**, e a página do jogo no Vapor mostra as últimas. Nos jogos da Steam, quem captura é a Steam.
- **Alt + R** mostra números pequenos sobre o jogo: FPS, placa de vídeo, processador e memória. Aperte de novo para esconder. Para o FPS, o Windows pede sua permissão uma vez, em **Settings > In the game**. Lá você também troca a tecla ou desliga tudo.
- **Stop**, ao lado do botão de jogar, fecha o jogo. Salve antes.

O jogo precisa estar em janela ou em tela cheia sem bordas.

## Removeu algo sem querer?

- **Hide**, no menu do botão direito, leva o jogo para **Hidden games**, no fim da lista. **Unhide** traz de volta.
- **Remove from library**, em **Properties**, tira o jogo da lista. Os arquivos ficam, e **Settings > Removed games** traz ele de volta com o tempo de jogo.
- **Uninstall** remove o jogo de verdade. Uma pasta da sua pasta de jogos vai para a lixeira, um jogo instalado pelo Vapor é apagado. Steam, Epic, GOG e Windows removem o que instalaram.
- Botões vermelhos precisam ser segurados por um instante, então um clique errado não faz nada.

## Meus dados estão seguros?

- **Nenhuma senha no Vapor.** Você entra na página da Epic ou da GOG. O Vapor só recebe uma chave da sua conta, e ela é apagada quando você sai.
- **Tudo fica no seu PC.** A chave é criptografada pelo Windows e só funciona para o seu usuário. O Vapor não tem servidor e não coleta nada.
- **Uma exceção:** enquanto um jogo baixa ou um jogo da Epic inicia, o programa auxiliar precisa da chave em um arquivo legível. O Vapor apaga esse arquivo logo depois.
- **Qualquer um pode conferir.** Nenhum programa é perfeitamente seguro. Se achar uma falha, avise [em particular](https://github.com/bimonator/vapor/security/advisories/new).

O Vapor fala direto com outros servidores: Steam, Epic, GOG, CheapShark, GamerPower, SteamGridDB (só com a sua própria chave), coleções de capas e fontes de notícias. Eles veem seu endereço IP, como em qualquer site. As interfaces das lojas não são oficiais e podem parar de funcionar.

## Participe e licença

Achou um erro ou tem uma ideia? [Abra uma issue](https://github.com/bimonator/vapor/issues), de preferência em inglês. Não precisa saber programar.

Copyright (C) 2026 bimonator. [GPL-3.0](LICENSE). O Vapor vem sem garantia, e você usa por sua conta e risco. Ele não traz jogos, e não tem ligação com Valve, Epic Games, GOG ou as outras empresas citadas aqui. O texto da licença em inglês é o que vale.

---

# Español

Un launcher de juegos ligero para Windows. Steam, Epic, GOG, emuladores y tus propios juegos `.exe` están en una sola biblioteca, así que ya no tienes que buscar en cinco launchers. Gratis, de código abierto, sin cuenta de Vapor y sin rastreo. Vapor en sí está en inglés y alemán.

> **Esto es una beta.** Está pensada para el día a día, pero todavía puede tener errores. Si algo sale mal, [avísanos](https://github.com/bimonator/vapor/issues).

**[Descargar Vapor](https://github.com/bimonator/vapor/releases/latest/download/Vapor-Setup.exe)**

## Primeros pasos

1. Descarga **[Vapor-Setup.exe](https://github.com/bimonator/vapor/releases/latest/download/Vapor-Setup.exe)** y ábrelo. Si el navegador dice que el archivo se descarga poco, elige conservarlo.
2. Windows muestra un aviso azul. Haz clic en **Más información** y luego en **Ejecutar de todas formas**.
3. Haz clic en **Siguiente** hasta terminar. Por el camino puedes elegir otra carpeta, pero no hace falta.

Eso es todo. Vapor se abre, y desde ahora lo tienes en el escritorio y en el menú Inicio. Los juegos de Steam y de otros launchers aparecen solos.

**¿Por qué el aviso?** Windows lo muestra con todos los programas sin firma de pago. Todo el código de Vapor está en esta página, y GitHub muestra una suma de comprobación (SHA-256) de cada descarga. Si Windows bloquea Vapor sin la opción **Ejecutar de todas formas**, Smart App Control está activado. Déjalo activado, no vale la pena apagarlo por Vapor.

### Epic Games y GOG

1. Haz clic en el engranaje de arriba a la derecha y ve a **Accounts**.
2. Haz clic en **Sign in**. La página que se abre es la de la propia tienda, Vapor nunca ve tu contraseña.
3. Tus juegos aparecen en la biblioteca. Elige uno, haz clic en **Install** y selecciona una carpeta.

No necesitas el Epic Games Launcher ni GOG Galaxy. Haz clic otra vez en el botón durante la descarga para pausarla o cancelarla. Para borrar un juego, abre su menú **⋯** y elige **Uninstall**. Los mods y las partidas guardadas dentro de la carpeta del juego también se borran. Deja Vapor abierto mientras se descarga un juego.

### Steam

Steam tiene que estar instalado. Vapor encuentra tus juegos, los inicia y le pasa las instalaciones a Steam.

### Actualizar o quitar Vapor

Cuando hay una versión nueva, arriba se ilumina un botón con su número, por ejemplo **Get 0.6.0**. Un clic, y Vapor descarga la actualización, la comprueba y se reinicia. La biblioteca, las claves, las cuentas y los ajustes se quedan.

**¿Todavía usas Vapor desde un zip (0.5.7 o anterior)?** Ejecuta `Vapor-Setup.exe` una vez y borra después la carpeta antigua. Tu biblioteca se queda.

Para quitarlo, abre **Configuración > Aplicaciones** en Windows y desinstala Vapor como cualquier otro programa. Los juegos instalados y tu biblioteca se quedan en el PC. Para borrar también la biblioteca, elimina las dos carpetas `com.gamelauncher.app`, en `%APPDATA%` y en `%LOCALAPPDATA%`.

## Ligero para tu PC

Con 141 juegos en un PC con Windows 11, Vapor ocupa unos 160 MB de memoria en uso y unos 100 MB en reposo, con casi 0 % de CPU. Detrás de un juego se paran todas las animaciones. Una vez cerrado, no queda nada en marcha.

## Durante el juego

- **F12** hace una captura. Se guarda en **Imágenes > Vapor**, y la página del juego en Vapor muestra las últimas. En los juegos de Steam la hace Steam.
- **Alt + R** muestra números pequeños sobre el juego: FPS, tarjeta gráfica, procesador y memoria. Púlsalo otra vez para ocultarlos. Para los FPS, Windows pide tu permiso una vez, en **Settings > In the game**. Allí también cambias la tecla o lo desactivas.
- **Stop**, junto al botón de jugar, cierra el juego. Guarda antes.

El juego tiene que estar en ventana o en pantalla completa sin bordes.

## ¿Has quitado algo sin querer?

- **Hide**, en el menú del botón derecho, lleva el juego a **Hidden games**, al final de la lista. **Unhide** lo recupera.
- **Remove from library**, en **Properties**, quita el juego de la lista. Sus archivos se quedan, y **Settings > Removed games** lo recupera con su tiempo de juego.
- **Uninstall** quita el juego de verdad. Una carpeta de tu carpeta de juegos va a la papelera, un juego instalado por Vapor se borra. Steam, Epic, GOG y Windows quitan lo que instalaron.
- Los botones rojos hay que mantenerlos pulsados un momento, así que un clic por error no hace nada.

## ¿Están seguros mis datos?

- **Ninguna contraseña en Vapor.** Inicias sesión en la página de Epic o GOG. Vapor solo recibe una clave para tu cuenta, y al cerrar sesión se borra.
- **Todo se queda en tu PC.** Windows cifra la clave y solo sirve para tu usuario. Vapor no tiene servidor y no recopila nada.
- **Una excepción:** mientras se descarga un juego o se inicia uno de Epic, el programa auxiliar necesita la clave en un archivo legible. Vapor lo borra justo después.
- **Cualquiera puede comprobarlo.** Ningún programa es perfectamente seguro. Si encuentras un fallo, avísanos [en privado](https://github.com/bimonator/vapor/security/advisories/new).

Vapor consulta otros servidores directamente: Steam, Epic, GOG, CheapShark, GamerPower, SteamGridDB (solo con tu propia clave), colecciones de carátulas y fuentes de noticias. Ven tu dirección IP, como cualquier página web. Las interfaces de las tiendas no son oficiales y pueden dejar de funcionar.

## Participa y licencia

¿Has encontrado un error o tienes una idea? [Abre una issue](https://github.com/bimonator/vapor/issues), mejor en inglés. No hace falta saber programar.

Copyright (C) 2026 bimonator. [GPL-3.0](LICENSE). Vapor viene sin garantía y lo usas bajo tu propia responsabilidad. No incluye juegos, y no tiene relación con Valve, Epic Games, GOG ni las demás empresas nombradas aquí. Vale el texto de la licencia en inglés.

---

# Italiano

Un launcher di giochi leggero per Windows. Steam, Epic, GOG, emulatori e i tuoi giochi `.exe` stanno in una sola libreria, così non devi più cercare in cinque launcher. Gratuito, open source, senza account Vapor e senza tracciamento. Vapor stesso è in inglese e tedesco.

> **Questa è una beta.** È pensata per l'uso quotidiano, ma può ancora avere errori. Se qualcosa non va, [faccelo sapere](https://github.com/bimonator/vapor/issues).

**[Scarica Vapor](https://github.com/bimonator/vapor/releases/latest/download/Vapor-Setup.exe)**

## Per iniziare

1. Scarica **[Vapor-Setup.exe](https://github.com/bimonator/vapor/releases/latest/download/Vapor-Setup.exe)** e aprilo. Se il browser dice che il file viene scaricato raramente, scegli di conservarlo.
2. Windows mostra un avviso blu. Fai clic su **Ulteriori informazioni** e poi su **Esegui comunque**.
3. Fai clic su **Avanti** fino alla fine. Durante il percorso puoi scegliere un'altra cartella, ma non è necessario.

Tutto qui. Vapor si apre, e da adesso lo trovi sul desktop e nel menu Start. I giochi di Steam e degli altri launcher compaiono da soli.

**Perché l'avviso?** Windows lo mostra per ogni programma senza una firma a pagamento. Tutto il codice di Vapor è su questa pagina, e GitHub mostra un checksum (SHA-256) per ogni download. Se Windows blocca Vapor senza **Esegui comunque**, Smart App Control è attivo. Lascialo attivo, non vale la pena spegnerlo per Vapor.

### Epic Games e GOG

1. Fai clic sull'ingranaggio in alto a destra e vai su **Accounts**.
2. Fai clic su **Sign in**. La pagina che si apre è quella del negozio stesso, Vapor non vede mai la tua password.
3. I tuoi giochi compaiono nella libreria. Scegline uno, fai clic su **Install** e seleziona una cartella.

Non ti servono l'Epic Games Launcher o GOG Galaxy. Fai di nuovo clic sul pulsante durante il download per metterlo in pausa o annullarlo. Per eliminare un gioco, apri il suo menu **⋯** e scegli **Uninstall**. Spariscono anche le mod e i salvataggi nella cartella del gioco. Tieni Vapor aperto mentre un gioco si scarica.

### Steam

Steam deve essere installato. Vapor trova i tuoi giochi, li avvia e passa le installazioni a Steam.

### Aggiornare o rimuovere Vapor

Quando c'è una nuova versione, in alto si illumina un pulsante con il suo numero, per esempio **Get 0.6.0**. Un clic, e Vapor scarica l'aggiornamento, lo controlla e si riavvia. Libreria, chiavi, account e impostazioni restano.

**Usi ancora Vapor da uno zip (0.5.7 o precedente)?** Esegui `Vapor-Setup.exe` una volta e poi elimina la vecchia cartella. La tua libreria resta.

Per rimuoverlo, apri **Impostazioni > App** in Windows e disinstalla Vapor come qualsiasi altro programma. I giochi installati e la tua libreria restano sul PC. Per eliminare anche la libreria, cancella le due cartelle `com.gamelauncher.app`, in `%APPDATA%` e in `%LOCALAPPDATA%`.

## Leggero per il tuo PC

Con 141 giochi su un PC con Windows 11, Vapor usa circa 160 MB di memoria durante l'uso e circa 100 MB a riposo, con quasi lo 0% di CPU. Dietro a un gioco tutte le animazioni si fermano. Una volta chiuso, non resta nulla in esecuzione.

## Durante il gioco

- **F12** fa uno screenshot. Finisce in **Immagini > Vapor**, e la pagina del gioco in Vapor mostra gli ultimi. Nei giochi Steam lo fa Steam.
- **Alt + R** mostra piccoli numeri sopra il gioco: FPS, scheda video, processore e memoria. Premi di nuovo per nasconderli. Per gli FPS Windows chiede il tuo permesso una volta, in **Settings > In the game**. Lì puoi anche cambiare il tasto o disattivare tutto.
- **Stop**, accanto al pulsante per giocare, chiude il gioco. Prima salva.

Il gioco deve essere in finestra o a schermo intero senza bordi.

## Hai rimosso qualcosa per sbaglio?

- **Hide**, nel menu del tasto destro, sposta il gioco in **Hidden games**, in fondo alla lista. **Unhide** lo riporta indietro.
- **Remove from library**, in **Properties**, toglie il gioco dalla lista. I file restano, e **Settings > Removed games** lo riporta indietro con il suo tempo di gioco.
- **Uninstall** rimuove davvero il gioco. Una cartella della tua cartella dei giochi va nel cestino, un gioco installato da Vapor viene eliminato. Steam, Epic, GOG e Windows rimuovono ciò che hanno installato.
- I pulsanti rossi vanno tenuti premuti per un momento, quindi un clic sbagliato non fa nulla.

## I miei dati sono al sicuro?

- **Nessuna password in Vapor.** Accedi sulla pagina di Epic o GOG. Vapor riceve solo una chiave per il tuo account, e quando esci viene eliminata.
- **Tutto resta sul tuo PC.** La chiave è cifrata da Windows e vale solo per il tuo utente. Vapor non ha server e non raccoglie nulla.
- **Un'eccezione:** mentre un gioco si scarica o un gioco Epic si avvia, il programma di supporto ha bisogno della chiave in un file leggibile. Vapor lo elimina subito dopo.
- **Chiunque può controllare.** Nessun programma è perfettamente sicuro. Se trovi una falla, segnalala [in privato](https://github.com/bimonator/vapor/security/advisories/new).

Vapor interroga direttamente altri server: Steam, Epic, GOG, CheapShark, GamerPower, SteamGridDB (solo con la tua chiave), raccolte di copertine e fonti di notizie. Vedono il tuo indirizzo IP, come ogni sito web. Le interfacce dei negozi non sono ufficiali e possono smettere di funzionare.

## Partecipa e licenza

Hai trovato un errore o hai un'idea? [Apri una issue](https://github.com/bimonator/vapor/issues), meglio se in inglese. Non serve saper programmare.

Copyright (C) 2026 bimonator. [GPL-3.0](LICENSE). Vapor è fornito senza garanzia e lo usi a tuo rischio. Non contiene giochi, e non ha legami con Valve, Epic Games, GOG o le altre aziende nominate qui. Fa fede il testo inglese della licenza.
