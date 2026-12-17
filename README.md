# DraveEdit

Website-bouwer zonder code: bouw een webpagina door blokjes te slepen, met live voorbeeld en export naar gewone HTML of een installeerbare PWA. Alles draait lokaal. Onderdeel van de Dravenlock-reeks.

![DraveEdit](snelgids/hoofd.png)

*Categorie: Tools en kantoor · versie 1.0 · nu in Rust: 1,3 MB in plaats van 511 MB, start in minder dan een seconde*

## 🎬 Uitlegvideo

[![Uitlegvideo DraveEdit](https://dravenlock.nl/video/DraveEdit.jpg)](https://dravenlock.nl/video/DraveEdit.mp4)

[▶ Bekijk de uitlegvideo](https://dravenlock.nl/video/DraveEdit.mp4) (ongeveer 2 minuten, Nederlands)

## ⬇️ Downloaden (Windows, niets installeren)

### [👉 Download DraveEdit 1.0](https://github.com/mbrv4ever/DraveEdit/releases/latest)

1. Download het **.zip**-bestand en pak het uit (rechtsklik → **Alles uitpakken...**).
2. Laat **DraveEdit.exe** en **WebView2Loader.dll** samen in de map staan.
3. Dubbelklik op **DraveEdit.exe**.

> Zie je een blauw scherm "Windows heeft uw pc beschermd"? Klik op **Meer informatie** → **Toch uitvoeren**.

## Wat kan het?

- Koppen, tekst, knoppen, afbeeldingen, secties, rijen, menu's en formulieren slepen.
- Eigenschappen zonder code: kleur, grootte, uitlijning, en een stijl voor de hele pagina.
- Voorbeeld voor Desktop, Tablet en Mobiel, en met één klik in je eigen browser.
- Exporteren als 1 HTML-bestand, als website-zip of naar een map (HTML + CSS + PWA).
- Toegankelijk: tekst groter/kleiner, hoog contrast, licht/donker thema, controle op toegankelijkheid.
- Nederlands en Engels. Draagbaar: instellingen staan naast het programma.

Snelgids: [Nederlands](DraveEdit-Snelgids.pdf) · [English](DraveEdit-QuickGuide.pdf)

## Vanaf de broncode

Rust (stable). DraveEdit gebruikt WebView2, de browser-motor van Windows (via `wry`/`tao`). Bouwen voor Windows:
`cargo build --release --target x86_64-pc-windows-gnu` en zet `WebView2Loader.dll` (uit `webview2-com-sys`) naast de exe.
De editor zelf staat in `src/editor.html` (gemaakt met `maak_editor.py` uit `editor_orig.html` + `app_laag.html`).

## Licentie

Vrije software onder de **GNU GPL v3.0** (zie [LICENSE](LICENSE)). Gemaakt door **Dravenlock** (Roger & Claudio). Donaties welkom, nooit verplicht.
