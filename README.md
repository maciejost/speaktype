# BM Speak

Diktering uten nett for macOS. Hold inne en tast, snakk, slipp – så ligger teksten klar til innliming. Talen gjøres om til tekst på Macen din, og ingenting sendes noe sted.

Hurtigtasten er ⌃⇧Mellomrom, eller en du velger selv. Teksten kopieres til utklippstavlen, og du limer inn med ⌘V. I [herdr](#herdr) havner den rett i panen. Under Innstillinger kan du i tillegg velge en **ekstra hurtigtast** som virker likt, for eksempel en ledig tast som F18 på et eksternt tastatur.

Mikrofonen er den eneste tilgangen appen trenger.

Appen har tre faner: **Historikk**, **Ordbok** og **Innstillinger**, i et smalt vindu.

## Modell og språk

BM Speak transkriberer **norsk og engelsk** med én modell, **Whisper Large v3 Turbo** (komprimert, 547 MB), som gir best balanse mellom fart og nøyaktighet for begge språkene. Modellen følger med i appen sammen med Neural Engine-delen sin, så ingenting lastes ned, og BM Speak virker helt uten nett. Første oppstart tar et par minutter mens macOS gjør modellen klar for Neural Engine; etter det starter den raskt. Under Innstillinger velger du norsk, engelsk eller gjenkjenning, som velger ett av de to språkene for hver diktering.

Fagord for utviklere ligger i [`desktop/src-tauri/glossary.txt`](desktop/src-tauri/glossary.txt): rundt 650 termer innen frontend, Java-backend og DevOps. Whisper får ordene fra Ordbok og termene øverst i filen som hint. Termer med særegen skrivemåte rettes også etter transkribering, så «type script», «nodejs» og «at get mapping» blir «TypeScript», «Node.js» og «@GetMapping». Rediger filen og bygg på nytt for å endre den. Fyllord («øh», «um») fjernes alltid, og et punktum på slutten droppes når du dikterer bare et ord, en lenke eller en e-postadresse.

## herdr

Kjører du kodeagenter som Claude Code i [herdr](https://herdr.dev), skriver BM Speak teksten rett i panen som har fokus i herdr, uten ⌘V. Utklippstavlen blir ikke rørt. Det skjer når:

- **Send til herdr** er på under Innstillinger (det er det fra start),
- en terminal (Ghostty, Terminal, iTerm2, kitty, WezTerm, Alacritty, Warp …) er appen du står i, og
- herdr kjører.

Teksten sendes uten Enter, og linjeskift blir mellomrom, så du kan lese over før du sender. Svarer ikke herdr, kopieres teksten som ellers. BM Speak bruker herdrs lokale socket, `~/.config/herdr/herdr.sock`. For navngitte herdr-sesjoner skriver herdr-pluginen `local.bm-speak` socketen til `~/.local/state/bm-speak/herdr.json` når herdr starter.

Menylinjemenyen og **Send til herdr** under Innstillinger viser om herdr svarer, og hvor mange agenter den har.

Har du flere terminalvinduer, sendes teksten til herdrs fokuserte pane også når et vindu uten herdr er fremst. Slå av **Send til herdr** hvis det er i veien.

## Kjøkkenmodus

Snakk med Claude Code i herdr uten å se på skjermen, for eksempel mens du vasker opp. Slå på **Kjøkkenmodus** fra menylinjen eller under Innstillinger. Mens den er på, har menylinjeikonet en prikk, og pillen nederst på skjermen viser en kokkelue med en grønn prikk når herdr svarer. Da:

- sendes dikteringen med Enter til agenten du sist snakket med, eller panen som har fokus i herdr
- holder ett trykk på hurtigtasten: opptaket stopper av seg selv når du tier (bakgrunnsstøy som rennende vann teller ikke som tale)
- leses svaret opp når Claude er ferdig, uten kode, tabeller og lenker, og lange svar stopper etter et halvt minutt («Resten står i panen.»). Spør Claude om tillatelse, sier BM Speak det.
- stopper et trykk på hurtigtasten opplesingen og starter neste diktering

Si én av disse i stedet for en prompt:

| Si | Hva skjer |
| --- | --- |
| «stopp» | slutter å lese opp |
| «gjenta» | leser forrige svar på nytt |
| «avbryt» | avbryter Claude (Esc) |
| «bytt til …» | neste prompt går til agenten med det navnet, workspacet eller mappa |
| «ja», «nei», «en», «to», «tre» | svarer på et spørsmål om tillatelse (bare når et venter) |

Med **Lytt etter «Claude»** trenger du ikke hurtigtasten: BM Speak lytter hele tiden i kjøkkenmodus og reagerer på det som starter med «Claude, …» («Claude, kjør testene», «Claude, stopp»). Bare «Claude» starter en diktering. Det du sier uten «Claude» først, blir ikke lagret. Lyttingen tar pause mens svaret leses opp.

Svarene kommer fra en Claude Code-hook (`claude-sandbox/hooks/bm-speak.sh` i [maciejost/setup](https://github.com/maciejost/setup)), som legger dem i `~/.local/state/bm-speak/inbox/` mens kjøkkenmodus er på. Opplesingen bruker macOS sin innebygde stemme. Velg stemme og prøv den under Innstillinger, og last ned en bedre norsk stemme i Systeminnstillinger (søk etter «Opplest innhold»).

## Tilganger

BM Speak krever ingen endringer i personverninnstillinger, administratortilgang eller unntak i MDM:

| Tilgang | Trengs? |
| --- | --- |
| Mikrofon | Ja. macOS spør første gang du dikterer; klikk **Tillat**. |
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
- `desktop/src-tauri/src/`: kjernen (Rust): lyd, transkribering, diktering, utklippstavle, herdr og historikk.
- `desktop/src-tauri/src/platform/`: det som er spesifikt for macOS: mikrofontilgang og hvilken app som er fremst.

## Lisens

MIT, se [LICENSE](LICENSE).
