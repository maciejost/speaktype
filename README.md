# BM Speak

Diktering uten nett for macOS. Hold inne en tast, snakk, slipp – så havner teksten der markøren står. Talen gjøres om til tekst på Macen din, og ingenting sendes noe sted.

Appen virker **uten tilgang til tilgjengelighet** (Accessibility), som ofte er sperret på administrerte Macer:

| | Med tilgjengelighet | Uten tilgjengelighet |
| --- | --- | --- |
| Hurtigtast | fn (eller en annen enkelt modifikatortast) | ⌃⇧Mellomrom, eller en egen hurtigtast |
| Resultat | Limes inn i appen du står i | Kopieres til utklippstavlen; trykk ⌘V |

BM Speak sjekker dette selv. Får appen tilgjengelighet senere, bytter den tilbake til fn og automatisk innliming uten omstart.

Under Innstillinger kan du i tillegg velge en **ekstra hurtigtast** som virker likt, for eksempel en ledig tast som F18 på et eksternt tastatur. Den virker også uten tilgjengelighet.

Appen har tre faner: **Historikk**, **Ordbok** og **Innstillinger**, i et smalt vindu.

## Modell og språk

BM Speak transkriberer **norsk og engelsk** med én modell, **Whisper Large v3 Turbo** (komprimert, 547 MB), som gir best balanse mellom fart og nøyaktighet for begge språkene. Modellen følger med i appen sammen med Neural Engine-delen sin, så ingenting lastes ned, og BM Speak virker helt uten nett. Første oppstart tar et par minutter mens macOS gjør modellen klar for Neural Engine; etter det starter den raskt. Under Innstillinger velger du norsk, engelsk eller gjenkjenning, som velger ett av de to språkene for hver diktering.

Fagord for utviklere ligger i [`desktop/src-tauri/glossary.txt`](desktop/src-tauri/glossary.txt): rundt 650 termer innen frontend, Java-backend og DevOps. Whisper får ordene fra Ordbok og termene øverst i filen som hint. Termer med særegen skrivemåte rettes også etter transkribering, så «type script», «nodejs» og «at get mapping» blir «TypeScript», «Node.js» og «@GetMapping». Rediger filen og bygg på nytt for å endre den. Fyllord («øh», «um») fjernes alltid, og et punktum på slutten droppes når du dikterer bare et ord, en lenke eller en e-postadresse.

## herdr

Kjører du kodeagenter som Claude Code i [herdr](https://herdr.dev), skriver BM Speak teksten rett i panen som har fokus i herdr. Det krever ikke tilgjengelighet, og utklippstavlen blir ikke rørt. Det skjer når:

- **Send til herdr** er på under Innstillinger (det er det fra start),
- en terminal (Ghostty, Terminal, iTerm2, kitty, WezTerm, Alacritty, Warp …) er appen du står i, og
- herdr kjører.

Teksten sendes uten Enter, og linjeskift blir mellomrom, så du kan lese over før du sender. Svarer ikke herdr, limes teksten inn eller kopieres som ellers. BM Speak bruker herdrs lokale socket, `~/.config/herdr/herdr.sock`. For navngitte herdr-sesjoner skriver herdr-pluginen `local.bm-speak` socketen til `~/.local/state/bm-speak/herdr.json` når herdr starter.

Har du flere terminalvinduer, sendes teksten til herdrs fokuserte pane også når et vindu uten herdr er fremst. Slå av **Send til herdr** hvis det er i veien.

## Tilganger

BM Speak krever ingen endringer i personverninnstillinger, administratortilgang eller unntak i MDM:

| Tilgang | Trengs? |
| --- | --- |
| Mikrofon | Ja. macOS spør første gang du dikterer; klikk **Tillat**. |
| Tilgjengelighet | Nei. Valgfritt, for fn og automatisk innliming. |
| Overvåking av inndata | Nei |
| Skjermopptak, full disktilgang, automatisering | Nei |
| Administratorpassord | Nei. Legg appen i Programmer, eller kjør den fra hvor som helst. |

Appen går aldri på nett.

## Bygg

Krever macOS 13 eller nyere, Xcode Command Line Tools, Node 22+, Rust og CMake:

```sh
xcode-select --install
brew install cmake node
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Deretter:

```sh
cd desktop
npm install
npm run app        # kjør med automatisk omlasting
npm run app:build  # bygg src-tauri/target/release/bundle/macos/BM Speak.app (~1,8 GB)
npm run app:zip    # det samme, pluss BM Speak.zip ved siden av for deling
```

Første bygg laster ned talemodellen (547 MB) og Neural Engine-delen (1,1 GB) til `src-tauri/resources/models/` og sjekker SHA-256 for begge. De ligger ikke i git, siden de er for store.

## Installer

Det finnes ingen `.dmg`. Legg `BM Speak.app` i `~/Applications` (din egen programmappe, krever ikke administratortilgang) og åpne den:

```sh
mkdir -p ~/Applications
cp -R "src-tauri/target/release/bundle/macos/BM Speak.app" ~/Applications/
open ~/Applications/"BM Speak.app"
```

Fra zip-filen: dobbeltklikk den, og flytt `BM Speak.app` til `~/Applications`. Appen er ikke signert av Apple, så en nedlastet kopi blokkeres første gang. Tillat den under **Systeminnstillinger → Personvern og sikkerhet → Åpne likevel**, eller fjern nedlastingsmerket:

```sh
xattr -dr com.apple.quarantine ~/Applications/"BM Speak.app"
```

## Sjekk

```sh
cd desktop
npm run typecheck && npm test
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

## Oppbygning

- `desktop/src/`: grensesnittet (React). Farger, typografi og andre designverdier ligger i `src/styles/globals.css`.
- `desktop/src-tauri/src/`: kjernen (Rust): lyd, transkribering, diktering, innliming, herdr og historikk.
- `desktop/src-tauri/src/platform/`: det som er spesifikt for macOS: hurtigtaster, tilganger, innlimingssnarveien og hvilken app som er fremst.

## Lisens

MIT, se [LICENSE](LICENSE).
