# DraveKerkklok

Een torenklok voor op je computer die slaat zoals een echte kerkklok: 1 slag op het kwartier, 2 slagen op het halfuur en op het hele uur het aantal uren. Alleen overdag. Onderdeel van de Dravenlock-reeks.

![DraveKerkklok](snelgids/hoofd.png)

*Categorie: Tools en kantoor · versie 1.0 · in Rust: kleiner dan 1 MB*

## ⬇️ Downloaden (Windows, niets installeren)

### [👉 Download DraveKerkklok 1.0](https://github.com/mbrv4ever/DraveKerkklok/releases/latest)

1. Download het **.zip**-bestand en pak het uit (rechtsklik → **Alles uitpakken...**).
2. Laat **DraveKerkklok.exe** en **WebView2Loader.dll** samen in de map staan.
3. Dubbelklik op **DraveKerkklok.exe**.

> Zie je een blauw scherm "Windows heeft uw pc beschermd"? Klik op **Meer informatie** → **Toch uitvoeren**.

## Wat kan het?

- Torenklok met Romeinse cijfers en een tikkende secondewijzer.
- Slaat op het kwartier (1), het halfuur (2) en het hele uur (het aantal uren, zoals een echte kerk).
- Alleen overdag: zelf in te stellen (standaard 08:00 tot 22:00).
- Volume, aan/uit, proefslagen, en desgewenst starten als de computer aangaat.
- Het klokgeluid wordt door de app zelf berekend: geen geluidsbestanden.
- Nederlands en Engels. Draagbaar: instellingen staan naast het programma.

Snelgids: [Nederlands](DraveKerkklok-Snelgids.pdf) · [English](DraveKerkklok-QuickGuide.pdf)

## Vanaf de broncode

Rust (stable), met WebView2 (via `wry`/`tao`). Bouwen: `cargo build --release --target x86_64-pc-windows-gnu` en zet `WebView2Loader.dll` (uit `webview2-com-sys`) naast de exe.

## Licentie

Vrije software onder de **GNU GPL v3.0** (zie [LICENSE](LICENSE)). Gemaakt door **Dravenlock** (Roger & Claudio). Donaties welkom, nooit verplicht.
