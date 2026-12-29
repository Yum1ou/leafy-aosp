# Do zrobienia

Android ma być spójny z desktopowym LeafyUI: te same kolory, szkło, obramowania, czcionka, ikony, ruch.

## Dalej
- Muzyka: przy zmianie piosenki tło i kolory z okładki mają przechodzić płynnie, teraz przeskakują.
- Muzyka: zmiana okładki nie była jeszcze sprawdzona; rok i numer utworu w edycji; edycja kilku plików naraz.
- Przejrzysta soczewka i refrakcja tylko w aplikacjach Leafy: panele systemu jeszcze nie.
- Efekty tapety: kilka naraz; te do muzyki (korektor, pierścienie, kule) i zegar z kropek z desktopu.
- Nagrać od nowa zwiastun i zdjęcia do README (pokazują wersję 0.1).
- „Bez entera”: po uruchomieniu telefonu pierwszy PIN nadal potwierdza się enterem.
- Po odsłonięciu powiadomienia w panelu zostaje kłódka zamiast znaku aplikacji.
- Animacje do wyboru także dla panelu i innych okien, nie tylko aplikacji.
- Phone (3) i nowsze z matrycą Glyph: nie ma jeszcze znanej ścieżki w jądrze.
- Układ poziomy aparatu: sprawdzić na telefonie.
- Kilka plików naraz wybiera nadal okno Androida; nasze Pliki i Galeria oddają jeden.
- Utwory zachodzące na siebie: nie rozróżniają albumu bez przerw (wtedy ustawić 0).
- Testy jednostkowe `apps/host` (dziś się nie kompilują).

## Niesprawdzone
- Inny telefon pod PIN-em, blokada schowka, zdjęcia bez miejsca, nowe aplikacje bez internetu: napisane, nieprzeklikane.
- Oznaki wirusa: ocena po budowie pliku, próbowana tylko na aplikacjach testowych; bez listy znanych wirusów.
- Dwa odtwarzacze naraz: bez próby na dwóch prawdziwych aplikacjach.
- Druga przestrzeń (PIN „Inny telefon”) i prywatne powiadomienia: na telefonie, z prawdziwym odciskiem.
- Izolacja aplikacji: czy menedżery kopii, Tasker, inne sklepy potrzebują wyjątku (przełącznik jest w informacjach o aplikacji).
- Prawdziwy telefon, LineageOS 24, APatch, arm64.
- PIN pod przymusem, auto restart, wykrywanie gier, profile procesora, ukrywanie roota, gest trzema palcami,
  wspólny dźwięk, zrzuty chronionych ekranów, własny plik czcionki i emoji.

## Potem
- Android 16 (QPR1, QPR2): które hooki się nie wpinają; jeśli działa, przenieść nowe funkcje Androida 17.
- Launcher Minecraft Java do sklepu: silnik z PojavLaunchera albo następcy, interfejs Leafy, edytowalne przyciski na ekranie
  (miejsce, wielkość, przezroczystość, gesty, pad, układ na paczkę), logowanie kontem Microsoft.
- Leafy Desktop jako osobna aplikacja ze sklepu (`scrcpy --new-display`). W wersji desktopowej: okno z ekranem telefonu.

## Sound
- More DACs with an equaliser inside: only with a protocol that was checked on the real one
- "Straight to a DAC" for other apps and the DAC's equaliser were never tried on real hardware

## Headphones, as Apple treats its own
Done, tried only on the documented messages, never on real ones: AirPods, newer Beats, Nothing, CMF (battery of each and of the case, noise control), Fast Pair (reading only: changing the mode takes the key of Google's pairing); pause out of the ear for Apple's; in the panel's Bluetooth list and Android's own page.
- Lower the music while one speaks, strength of the adaptive mode, renaming, long press
- A card when the case opens, before they connect: needs listening to adverts all the time, so first see what it costs
- Older Androids refuse Apple's channel (a fault in their Bluetooth, fixed in newer ones)
- Sony, Galaxy Buds, Soundcore: own protocols; sound effects per headphones

## Privacy, as in GrapheneOS
Done: data over USB, unused Wi-Fi and Bluetooth off, new address at every joining, connectivity check, LTE only, no sensors for an app, copied text forgotten; tiles need unlocking.
- Fingerprint and PIN together; screenshots without the time and system version
- Not possible in a module: hardened memory allocator, memory tagging, hardened kernel
- The USB switch asks the port itself; the emulator has none, so it still has to be seen on a phone

## Music under the fingers
- Works in Leafy Music with songs from the phone; other players and network songs would need listening live, with a delay

## One module, light
- [x] Mounting (Magic Mount-rs instead of Hybrid Mount), Zygisk (NeoZygisk) and Xposed (Vector) inside LeafyAOSP; ones the phone has already go first
- [x] One native library for the seventeen basic apps, no manager of Vector
- [ ] On a phone with APatch: LeafyAOSP as the metamodule, another module mounted by it
- [ ] System services that are only a weight: measure, then a switch

## This round
- [x] Everything with an icon can be uninstalled but Settings and the store; the store's page Yours brings it back
- [x] Always-on display: always, for a while, with notifications, while charging, in set hours (all tried in the emulator)
- [ ] Dark in the pocket: the emulator's screen has no doze state, so Android does not listen to the sensor there; try on a phone
- [ ] Never on to the speaker: with a real DAC and Bluetooth headphones (the emulator cannot route to a pretended device)
- [x] The fuse in two steps (first without hooks), what was chosen coming back after a start without the module
- [x] Boot animation made and mounted, long screenshots of Leafy's pages, the weekly look for updates planned
- [ ] Boot animation seen on a phone (the emulator starts before root)
- [x] Notes, alarms, playlists and permissions come back after a start without the module (website logins of the browser do not)
- [x] Effects per output, songs that overlap, downloads after leaving the app, a file, picture or contact for another app, glass behind recent apps, a running timer in notifications and the status bar
- [ ] Effects per output with a real second output (the emulator has one)
- [ ] Restart when not unlocked: a real one, with a PIN

## README: comparison
- A small table: Leafy next to LineageOS, AxionOS, HyperOS, Nothing OS, One UI and Pixel. Only facts with a source checked at the time of writing (with its date), and rows where the others win too (camera processing, Play Integrity, Pixel's hardening), nothing Leafy has that was not tested.
- Whenever a change alters a Leafy result in the table, update README in the same commit; check it again before every release.
- [x] Keyboard: a row of digits, a row of quick things with the texts copied lately (both off at first)
- [ ] Memory: 155 MB more than without Leafy in the emulator; Vector's service alone is 64 MB. Measure on a phone, beside plain LineageOS 24
