# ReelNotes – uppsetning á vinnustað (Windows og Mac)

## Hvernig þetta virkar
* Öll myndbönd eru í einni sameiginlegri möppu á netþjóninum.
* Hver starfsmaður opnar ReelNotes og velur sömu möppu (á Windows t.d. `\\netthjonn\Myndbond`,
  á Mac t.d. `/Volumes/Myndbond` eftir að drifið er tengt í Finder með *Go → Connect to Server*).
* Hvert myndband á **eina sameiginlega athugasemdaskrá** sem allir lesa og skrifa í:
  `_ReelNotes\<nafn myndbandsins>.json` í sömu möppu og myndbandið. Þar eru
  athugasemdir, teikningar, „Lokið“-merki og **Samþykkt** frá öllum.
* Skráin liggur alltaf við hlið myndbandsins, svo allar tölvur nota sömu skrána, sama hvaða
  möppu hver og einn valdi í safninu eða hvort myndbandið var opnað beint.
* Þegar einhver vistar er skráin læst í brot úr sekúndu, nýjasta útgáfan lesin, breytingunni
  bætt við og skráin skrifuð aftur. Því geta margir vistað samtímis án þess að neitt glatist.
  Ef netið dettur út bíða breytingarnar og eru vistaðar um leið og samband næst.
* ReelNotes les breytingar annarra á 3 sekúndna fresti og birtir tilkynningu neðst til hægri.
* Athugasemdir úr eldri útgáfum (mappan `_athugasemdir`, eða ein skrá á hvern starfsmann) eru
  færðar sjálfkrafa yfir í `_ReelNotes` næst þegar myndbandið er opnað. Gömlu skrárnar eru ekki
  snertar og má eyða þegar allir eru komnir með nýju útgáfuna.
* Allar tölvur þurfa að vera með sömu útgáfu af ReelNotes. Athugasemdir sem eldri útgáfa skrifar
  í `_athugasemdir` eftir að nýja útgáfan er komin sjást ekki fyrr en myndbandið er opnað aftur.

## Safnið – eins og Explorer / Finder
* Efst í safninu eru **til baka**, **áfram** og **upp um möppu** (líka Alt+← / Alt+→ / Alt+↑;
  á Mac Cmd+[ / Cmd+] / Cmd+↑) og **slóðareitur**.
* **Líma slóð:** afritaðu slóð úr Explorer (t.d. *Afrita sem slóð* / *Copy as path*) eða Finder
  (*Option+Cmd+C*), límdu hana í slóðareitinn og ýttu á Enter. Það má líka ýta á Ctrl+V hvar sem
  er í ReelNotes (utan textareita), eða draga möppu eða myndband inn í gluggann. Ef slóðin vísar á
  myndband opnast mappan þess og myndbandið líka.
* Slóð frá Windows (`Y:\Verk\…`) virkar líka á Mac og öfugt, ef sami hluti slóðarinnar finnst
  undir heimamöppunni.
* Undir slóðareitnum er **möppuslóðin**: smelltu á möppu til að fara þangað. Húsið fer í
  heimamöppuna (þá sem valin var með „Mappa…“ eða í uppsetningu).
* **Stjarnan** festir möppuna í flýtileiðir (eins og hliðarstikan í Finder).
* Möppur birtast fyrst, með fjölda myndbanda og opinna athugasemda; svo myndböndin, sem birtast
  eins og áður. Hægrismelltu til að *Afrita slóð* eða *Sýna í Explorer / Finder*.
* **Draga út:** gríptu myndband í safninu og dragðu það yfir í Explorer/Finder, tölvupóst,
  Teams/Slack eða klippiforrit. Skráin er afrituð; frumritið á netdrifinu breytist ekki.
* Leit og síurnar (Til mín, Opið, …) leita í opnu möppunni og öllum undirmöppum hennar.

## Klippa – setja klippur saman
Efst í miðjunni eru tveir flipar: **Rýna** (athugasemdir, eins og áður) og **Klippa**.
1. Í **Klippa**: dragðu myndbönd úr safninu niður á tímalínuna (eða tvísmelltu á þau /
   hægrismelltu → *Setja á tímalínuna*).
2. Dragðu klippu til hliðar til að breyta röðinni. Dragðu enda klippu til að stytta hana.
3. Settu spilunarlínuna þar sem á að skera og ýttu á **S** (eða *Klippa hér*). Veldu
   óþarfa bút og ýttu á **Delete**. Ctrl+Z afturkallar.
4. Veldu klippu til að breyta **hraða** (0,25×–4×), **hljóðstyrk**, **dofnun** inn/út,
   **litum** (birta, birtuskil, mettun, hlýja), **litasíu** (Líflegt, Hlýtt, Svalt,
   Svarthvítt, Fölt, Dimmt) og til að **spegla** eða **snúa** (spjaldið hægra megin).
   **Ctrl+D** afritar. **F** frystir rammann við spilunarlínuna (3 s kyrrmynd).
   Ljósmyndir má líka setja á tímalínuna (3 s hver).
   Smelltu á **skil tveggja klippa** (◆) til að setja inn **millifærslu**: blöndun, gegnum svart,
   þurrka eða renna.
5. **T** (eða *+ Texti*) setur texta á myndina; veldu staðsetningu, stærð, lit og bakgrunn.
6. **+ Tónlist…** setur hljóðskrá undir myndina (eða dragðu hljóðskrá úr Explorer/Finder inn).
7. Ekkert valið (Esc): veldu **snið** – upprunalegt, 16:9, 9:16 (Reels/TikTok), 1:1 eða 4:5,
   *Passa* eða *Fylla* – gæði og rammahraða.
8. Ctrl+hjól eykur aðdrátt á tímalínunni; hlutir grípa í brúnir (Shift slekkur á því).
9. Smelltu á **Flytja út…** og veldu nafn. ffmpeg setur allt saman í eina MP4-skrá
   (H.264 + AAC); mappan opnast þegar það er búið.

Upprunalegu skrárnar breytast aldrei. Tímalínan geymist á tölvunni þinni á milli keyrslna.

## Tungumál
ReelNotes er bæði á íslensku og ensku. Veldu í valmyndinni **🌐 Íslenska / English**, í
**Stillingum** eða á upphafsskjánum. Hver notandi velur fyrir sig; athugasemdirnar sjálfar
breytast ekki.

## Ferlið
1. Yfirlesari opnar myndband, stöðvar á ramma, teiknar og skrifar hvað þarf að breyta.
   Í „Til:“ má velja hver á að laga (t.d. klipparann). Viðkomandi fær tilkynningu og
   myndbandið birtist undir **Til mín** í safninu.
2. Klipparinn lagar og hakar við **Lokið** við hverja athugasemd.
3. Þegar allt er lagað stendur „Allt lagað – tilbúið til samþykktar“ og sá sem ber ábyrgð
   smellir á **Samþykkt**. Allir sjá græna merkið strax.
4. Ef einhver skrifar nýja athugasemd eftir samþykkt opnast ferlið sjálfkrafa aftur.

## Uppsetning
**Windows:** keyrðu `ReelNotes-Setup.exe` á hverri tölvu (í möppunni `dist`). Það þarf ekki
stjórnandaréttindi; ffmpeg fylgir með, og flýtileið kemur í upphafsvalmyndina (og á skjáborðið
ef hakað er við). Uppsetningin er á ensku. Sameiginlega mappan er valin í forritinu sjálfu
með „Mappa…“. ReelNotes er fjarlægður í *Stillingar → Forrit*.

Uppsetning á margar tölvur í einu, án glugga og með sameiginlegu möppunni:
`ReelNotes-Setup.exe /SILENT /FOLDER="\\netthjonn\Myndbond"`

Til að smíða uppsetningarforritið aftur: settu upp Inno Setup (`winget install JRSoftware.InnoSetup`)
og keyrðu `packaging\build-installer.ps1`.

**Mac:** Uppsetningarskráin er `dist/ReelNotes.dmg` (virkar á M1–M4 og Intel, macOS 11+; ffmpeg
fylgir, svo ekkert annað þarf). Opnaðu hana á hverri Mac-tölvu og dragðu ReelNotes yfir í
Applications. Fyrsta skiptið þarf að leyfa forritið í *System Settings → Privacy & Security →
Open Anyway* (eða hægrismella → Open á eldri macOS). Nánar í `packaging/MAC-LEIDBEININGAR.md`,
sem fylgir líka með í dmg-skránni sem „Lestu mig“.
Til að smíða nýja dmg-skrá á Mac: `sh packaging/build-mac.sh`.

Flýtileið fyrir alla: `ReelNotes --folder "\\netthjonn\Myndbond"` stillir möppuna sjálfkrafa.
