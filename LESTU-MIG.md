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
  á Mac Cmd+[ / Cmd+] / Cmd+↑, og hliðarhnappar músarinnar) og **slóðareitur**.
* **Líma slóð:** afritaðu slóð úr Explorer (t.d. *Afrita sem slóð* / *Copy as path*) eða Finder
  (*Option+Cmd+C*), límdu hana í slóðareitinn og ýttu á Enter. Það má líka ýta á Ctrl+V hvar sem
  er í ReelNotes (utan textareita), eða draga möppu eða myndband inn í gluggann. Ef slóðin vísar á
  myndband opnast mappan þess og myndbandið líka.
* Slóð frá Windows (`Y:\Verk\…`) virkar líka á Mac og öfugt, ef sami hluti slóðarinnar finnst
  undir heimamöppunni.
* **Þessi tölva:** efst í möpputrénu og möppuslóðinni er *Þessi tölva* (á Mac *Tölvan*), með
  öllum drifum tölvunnar eins og í Explorer – staðbundnum diskum og netdrifum (t.d.
  „kassinn (\\192.168.8.129) (Y:)“). Upp-örin fer þangað frá rót drifs, og það má líka skrifa
  „Þessi tölva“ í slóðareitinn.
* Undir slóðareitnum er **möppuslóðin**: smelltu á möppu til að fara þangað. Húsið fer í
  heimamöppuna (þá sem valin var með „Mappa…“ eða í uppsetningu).
* **Stjarnan** festir möppuna í flýtileiðir (eins og hliðarstikan í Finder).
* Möppur birtast fyrst, með fjölda myndbanda og opinna athugasemda; svo myndböndin, sem birtast
  eins og áður. **Tvísmelltu á möppu til að opna hana** (einn smellur velur hana bara, eins og
  í Explorer). Í möpputrénu dugar einn smellur. Hægrismelltu til að *Afrita slóð* eða *Sýna í Explorer / Finder*.
* **Draga út:** gríptu myndband í safninu og dragðu það út fyrir gluggann yfir í Explorer/Finder, tölvupóst,
  Teams/Slack eða klippiforrit. Skráin er afrituð; frumritið á netdrifinu breytist ekki.
  **Margar í einu:** veldu skrárnar með Ctrl/Shift + smelli og gríptu í eina þeirra; þá fara
  allar valdar skrár út saman (merkið við músina segir t.d. „3 skrár“).
* **Zip-skrár:** veldu skrár og möppur (Ctrl/Shift + smellur virkar líka á möppur og aðrar
  skrár), hægrismelltu á eina þeirra → **Gera zip-skrá**. Zip-skráin kemur í sömu möppu.
  Tvísmelltu á zip-skrá (sjást með *Allar skrár*) og veldu möppuna sem á að afpakka henni í.
* **Afrita og líma við Explorer/Finder:** veldu skrár (eða möppu) í safninu og ýttu á
  **Ctrl+C** (Mac: Cmd+C), eða hægrismelltu → *Afrita*; límdu svo í Explorer/Finder, póst o.s.frv.
  Öfugt: afritaðu skrár í Explorer/Finder og ýttu á **Ctrl+V** í ReelNotes (eða hægrismelltu á
  möppu / autt svæði → *Líma hér*); þær eru afritaðar inn í möppuna sem er opin. Ekkert er
  yfirskrifað: ef nafnið er til fær nýja skráin „- afrit“ aftan við. Í klippiflipanum gildir
  þetta þegar músin er yfir safninu; annars afrita og líma Ctrl+C/V klippur á tímalínunni.
* Leit og síurnar (Til mín, Opið, …) leita í opnu möppunni og öllum undirmöppum hennar.
* **Færa myndband:** dragðu það úr listanum og slepptu á möppu (í listanum eða möpputrénu) –
  mappan lýsist upp. Skráin færist (er ekki afrituð) og athugasemdir og teikningar fylgja
  með. Ef hún er í notkun í öðru forriti eða skrá með sama nafni er þegar þar er ekkert fært.
* **Ný mappa:** hægrismelltu á autt svæði í listanum (eða á möppu, í möpputrénu eða á
  myndband) → *Ný mappa…*, skrifaðu nafnið og ýttu á Enter.
* **Úr Explorer:** þegar ReelNotes hefur verið opnað einu sinni bætast tveir valkostir við
  hægrismellsvalmyndina á .mp4- og .mov-skrám í Explorer: **Opna með ReelNotes** og
  **Þjappa fyrir Púls Media**. Ef ReelNotes er þegar opið fer skráin þangað (enginn nýr
  gluggi). Á Windows 11 eru þeir undir *Sýna fleiri valkosti* (Shift+F10).
* **Opna með → ReelNotes:** hægrismelltu á myndband (mp4, mov, mkv, avi, webm, mxf …) eða mynd
  í Explorer → *Opna með* (Open with) → **ReelNotes**. Á Mac: hægrismella í Finder → *Opna með*
  → **ReelNotes** (eftir að ReelNotes hefur verið sett í *Forrit* / Applications). Mappan opnast
  í safninu og skráin líka. ReelNotes verður ekki sjálfgefna forritið fyrir skrárnar, það
  bætist bara í listann.
* **Hvað sést og hvernig:** undir leitarreitnum velur þú **Margmiðlun** (bara myndbönd og
  myndir) eða **Allar skrár**, og **Listi** (smámyndir og staða) eða **Nánar** (tafla eins og
  „Details“ í Explorer: Nafn, Breytt, Tegund, Stærð). Smelltu á dálkheiti til að raða, aftur til
  að snúa röðinni við. Tvísmellur á aðra skrá opnar hana í forritinu sem Windows/Mac velur.
* **Velja margar skrár:** Ctrl + smellur bætir skrá við (eða tekur af), Shift + smellur velur
  allar skrár á milli. Hægrismelltu á eina þeirra → *Þjappa N myndböndum* eða *Eyða N skrám…*;
  Delete eyðir þeim líka öllum (spyr fyrst).
* **Eyða myndbandi:** hægrismelltu á það í safninu → *Eyða…*, eða veldu það og ýttu á
  **Delete** (á Mac Cmd+Backspace), og staðfestu (Enter eða *Eyða*). Myndbandið og
  athugasemdir þess fara í ruslafötuna (á Mac í ruslið) og má sækja þangað aftur. Á netdrifi
  er engin ruslafata: þá er eytt varanlega og ReelNotes varar við því fyrst.
* **Myndir:** JPG, PNG, WebP, TIFF og BMP birtast í safninu eins og myndbönd. Smelltu á mynd
  til að teikna á hana og skrifa athugasemdir (sama og á ramma í myndbandi).
* **Fjarlægja lýsigögn** (eins og Myndahreinsir): hægrismelltu á mynd í safninu → *🧹 Fjarlægja
  lýsigögn*, eða smelltu á hnappinn í verkfærastikunni þegar myndin er opin, eða hægrismelltu á
  hana í Explorer → *Fjarlægja lýsigögn (ReelNotes)*. Hreint afrit með **sama nafni og sniði**
  fer í möppuna **Hreinsað** við hlið myndarinnar; frumritið er óbreytt. Ný mynd er skrifuð úr
  mynddílunum einum, svo C2PA-, XMP-, EXIF/GPS- og gervigreindarlýsigögn fylgja ekki, litasniði
  er breytt í sRGB og myndin snýr rétt. JPEG er vistað með gæðum 95 (lítilsháttar endurþjöppun),
  WebP án taps. Ef afrit með sama nafni er þegar í *Hreinsað* er því ekki breytt. Vatnsmerki
  í mynddílunum sjálfum hverfa ekki.
* Of löng möppunöfn eru stytt með „…“ (allt nafnið sést þegar músin er yfir).

**Tungumál og texti:** ef myndband er með fleiri en eina hljóðrás (t.d. íslenskt og enskt tal)
eða texta (inni í skránni eða .srt/.ass/.vtt-skrá í sömu möppu) birtast **Tal:** og **💬** neðst
við spilarann og í forskoðunarglugganum. Textinn sést neðst á myndinni (líka á öllum skjánum). Síðasta val á tungumáli er
notað sjálfkrafa í næstu mynd. Myndtextar (PGS/DVD) eru ekki studdir.

**Allur skjárinn í Rýna:** litli ferningurinn neðst í hægra horni myndbandsins sýnir það á öllum
skjánum á sama hátt (frá sama ramma); Esc eða ferningurinn fer aftur í Rýna þar sem frá var horfið.

## Klippa – setja klippur saman
Efst í miðjunni eru tveir flipar: **Rýna** (athugasemdir, eins og áður) og **Klippa**.
Klippiflipinn er klippiforritið úr verkefninu „Video-Editor“ (viðmótið þar er á ensku).
1. Í **Klippa**: **dragðu myndband (eða mynd) úr safninu lengst til vinstri beint á
   tímalínuna** – blátt strik sýnir hvar það lendir; fyrir ofan aðalrásina fer það á
   yfirlagsrás. **Tvísmelltu** á myndband í safninu (í Klippa eða Rýna) til að spila það í sér glugga
   sem má draga hvert sem er, líka yfir á annan skjá; hann man hvar þú varst síðast í hverju
   myndbandi. Í litlum
   forskoðunarglugga (með hljóði og hljóðstyrk; ferningurinn neðst í hægra horni myndarinnar
   eða tvísmellur á hana setur hana á **allan skjáinn**: myndbandið fyllir skjáinn og
   stjórnhnapparnir hverfa eftir 5 sek. (birtast aftur þegar músin hreyfist), Esc til baka; *Setja á tímalínuna*
   þar setur það aftast). Hægrismellur →
   *Setja á tímalínuna* setur það líka aftast. Skrár úr Explorer/Finder má líka draga inn.
   **Texti og hljóðrásir myndbanda:** ef myndband er með texta (inni í skránni eða .srt við
   hliðina) eða fleiri en eina hljóðrás koma þau með á tímalínuna sem **sér lög** (merkt með
   tungumálinu). Fyrsti textinn (íslenskur ef hann er til) sést, hinir eru faldir; auka
   hljóðrásir eru þaggaðar. Kveiktu og slökktu með auganu / hátalaranum vinstra megin við lagið.
   Lögin fylgja myndbandinu ef það er fært. (Á stórum bíómyndum tekur smástund að lesa þetta.)
2. Efst í dálkinum hægra megin (fyrir ofan stillingar bútarins, svo spilarinn fái meira pláss;
   dragðu skilin á milli til að stækka annan hlutann) eru flokkarnir **Audio, Text, Stickers, Effects, Transition,
   Filters, Adjust**: smelltu á hlut eða dragðu hann á tímalínuna.
   Síðasti flokkurinn, **Vefmyndbönd**, sækir myndbönd af netinu: límdu slóð (YouTube, TikTok,
   Vimeo, Instagram, Facebook o.fl., ein eða fleiri), veldu gæði og smelltu á *Sækja*. Myndbandið
   fer í möppuna sem er opin í safninu og birtist þar þegar það er komið. Notað er sama tól og
   Stacher notar (yt-dlp); ef það er ekki á tölvunni er það sótt sjálfkrafa í fyrsta skipti.
   Sæktu aðeins efni sem þú eða vinnustaðurinn hefur leyfi til að nota.
3. Dragðu búta til á tímalínunni og dragðu enda til að stytta. **Alt + skrunhjól** (eða Ctrl + skrunhjól) þysjar tímalínuna inn og út um staðinn undir
   músinni. **Ctrl+B** sker við
   spilunarlínuna, **Delete** eyðir, Ctrl+Z / Ctrl+Shift+Z afturkalla / endurtaka,
   Ctrl+C / Ctrl+V afrita og líma, ← → færa um einn ramma.
   Í löngu verkefni er **skrunstika** neðst á tímalínunni: dragðu hnúðinn eða smelltu á
   stikuna til að stökkva þangað (blátt strik sýnir hvar spilunarlínan er). Ef spilunarlínan,
   bútur eða endi hans er dreginn út að hægri eða vinstri brún færist tímalínan sjálf með.
4. Veldu bút til að breyta honum í spjaldinu hægra megin: **Video** (stærð, staðsetning,
   snúningur, gegnsæi, speglun), **Audio** (hljóðstyrkur, dofnun), **Speed**, **Adjust** (litir)
   og **Transition**. Í myndinni má draga hlutinn til og grípa í horn til að breyta stærð.
   **Maski (Mask-flipinn):** teiknaðu með Bezier-penna beint í myndinni: smelltu til að setja
   punkt, smelltu og dragðu til að fá boga, og smelltu á fyrsta punktinn til að loka maskanum.
   Þá sést bara það sem er innan hans. Smelltu á línuna til að bæta við punkti þar (lögunin
   helst óbreytt og þú getur dregið hann strax). Dragðu punkta og handföng til að laga lögunina,
   tvísmelltu á punkt til að skipta milli skarps horns og mjúks boga, hægrismelltu til að eyða
   punkti og haltu Alt niðri til að brjóta bogann. **Feather** gerir brúnina mjúka, **Invert**
   snýr maskanum við, og *Rectangle* / *Ellipse* gefa tilbúna lögun til að byrja með. Maskinn
   fylgir klippunni þegar hún er færð, stækkuð eða snúið, og kemur eins út í útflutningi.
   **Margir punktar í einu:** haltu **Shift** niðri og smelltu á punkta til að velja fleiri
   (þeir verða bláir); dragðu einn þeirra og þeir færast allir saman. Hægrismellur á valinn
   punkt eyðir öllum völdu punktunum. Smellur á autt svæði hreinsar valið.
   **Samanburðarmaski** (í Maski-flipanum): settu klippu á yfirlagsrás fyrir ofan aðra klippu
   og veldu *Samanburðarmaski*. Þá kemur hvít lína yfir myndina: efri klippan sést hægra megin
   við hana og sú fyrir neðan vinstra megin. Dragðu línuna til hliðar til að sýna meira af
   annarri hvorri, dragðu litla hringinn neðst á línunni til að halla henni, og *Skipta um
   hlið* setur efri klippuna vinstra megin. *Mjúk brún* gerir skilin mjúk.
5. **Snið** undir myndinni velur lögun (t.d. 16:9 eða 9:16). Í *Upplýsingum* (þegar enginn bútur
   er valinn) → *Snið* → **Eigin stærð…** má slá inn breidd × hæð í dílum; útflutningurinn
   verður þá nákvæmlega þessi stærð.
   **Sjálfvirkur myndatexti:** *Text → Auto captions* (eða *Menu → Auto captions…*). Veldu
   tungumál (sjálfvirkt, íslenska, enska) og nákvæmni og smelltu á **Create captions**. Hlustað
   er á valda klippu, annars alla tímalínuna, og textinn fer á eigin textarás. Talgreiningin fer
   fram á tölvunni sjálfri (whisper.cpp); í fyrsta skipti er sótt forrit (9 MB) og líkan
   (150 MB / 490 MB / 1,5 GB) í `%APPDATA%\Rynir\whisper`. *Best* skilur íslensku langbest.
   Á Mac þarf fyrst `brew install whisper-cpp`.
   **Íslenska:** veldu *Icelandic – best (1.1 GB)* í *Accuracy* (velst sjálfkrafa þegar
   tungumálið er íslenska). Það er Whisper-líkan sem Language and Voice Lab við HR þjálfaði á
   um 1.000 klst. af íslensku tali (CC BY 4.0) og gerir langtum færri villur en hin.
   Glugginn byrjar á íslensku með þessu líkani og man síðasta val.
   **Tímasetning:** raddgreining (lítil skrá, 0,9 MB) finnur hvar talað er og hver talbútur er
   greindur sér. Hvert orð fær svo tíma eftir hljóðinu sjálfu (DTW), svo rauði kassinn er á
   orðinu sem er sagt – líka þótt líkanið missi af einhverju orði. Talið er greint í stuttum
   bútum (mest 6 sek.) svo ekkert detti út; það tekur um 2–3 sinnum lengd myndbandsins
   (2 mín. myndband ≈ 5 mín.).
   **Útlit (Look):** *Lines* = heilar línur. *Word by word (highlight)* = fá orð í einu (veldu
   hve mörg) með HÁSTÖFUM, og **litaður kassi færist undir orðið sem er sagt** – eins og í
   Reels/TikTok. Lit kassans má velja undir *Style of all captions → Highlight*, og þar má
   kveikja/slökkva á kassanum og hástöfunum. Kassinn fylgir talinu líka í útfluttu myndbandi.
   Allur textinn er breytanlegur: í listanum má endurskrifa hverja línu eða eyða henni, og
   undir *Style of all captions* breytirðu leturgerð, stærð, lit, feitletrun, útlínu, dökkum
   bakgrunni og hæð allra lína í einu. Smelltu á eina línu á tímalínunni til að breyta bara henni.
   Leturgerð má líka velja fyrir allan annan texta (eða velja leturskrá með *Font file…*).
6. **Export** efst til hægri setur allt saman í eina skrá (upplausn, rammahraði, gæði).
7. **Vista verkefnið:** hnappurinn **Save…** efst í klippiflipanum (eða Ctrl+S, eða
   *Skrá → Vista klippiverkefni*) vistar klippinguna sem `.rnedit`-skrá, t.d. á sameiginlega
   drifinu. Hnappurinn sýnir **Save ●** þegar eitthvað er óvistað og **Saved ✔** þegar allt er
   vistað. **Open…** (Ctrl+O) opnar verkefni; það má líka draga `.rnedit`-skrá inn í gluggann.
   **Með skrám:** í glugganum *Vista klippiverkefni* (fyrsta vistun eða *Vista sem…*) er hakið
   **Taka skrárnar á tímalínunni með**. Þá fer verkefnið og allar skrárnar á tímalínunni í eina
   `.meditz`-skrá (zip) sem má senda eða færa. Þegar hún er opnuð (líka með tvísmelli) afpakkar
   ReelNotes henni í möppu við hlið hennar og opnar verkefnið þaðan.
   Verkefnið man hvar myndböndin eru miðað við verkefnaskrána, svo það opnast líka á annarri
   tölvu (Windows eða Mac) ef möppurnar eru á sama stað á drifinu.
   Ef lokað er (eða nýtt verkefni opnað) með óvistuðum breytingum spyr ReelNotes:
   **Save / Don't save / Cancel**.

Upprunalegu skrárnar breytast aldrei. Klippingin geymist líka sjálfkrafa á tölvunni þinni á
milli keyrslna (klippingar úr eldri klippiflipanum færast ekki yfir).

## Tungumál
ReelNotes er bæði á íslensku og ensku. Veldu í valmyndinni **🌐 Íslenska / English**, í
**Stillingum** eða á upphafsskjánum. Hver notandi velur fyrir sig; athugasemdirnar sjálfar
breytast ekki.

## Ferlið
1. Yfirlesari opnar myndband, stöðvar á ramma, teiknar og skrifar hvað þarf að breyta.
   **Pinga:** skrifaðu **@** og byrjun nafnsins (t.d. `@Jó`) og smelltu á nafnið sem birtist,
   eða veldu fólk í „Til:“. Viðkomandi fær **tilkynningu í Windows/macOS** (líka þótt ReelNotes
   sé falið á bak við annað forrit), skilaboð neðst til hægri og tölu á **bjöllunni 🔔** efst
   til hægri. Í bjöllunni er listi yfir öll ping; smelltu á eitt til að opna myndbandið á
   réttum ramma. Þetta virkar sama hvaða möppu viðtakandinn er að skoða, og ping sem berast
   meðan forritið er lokað birtast næst þegar það er opnað.
   **Á staðarnetinu:** ReelNotes finnur sjálft aðra á sama neti sem eru með ReelNotes opið
   (grænn punktur • við nafnið í „Til:“ og í bjöllunni). Ping til þeirra fer beint á tölvuna
   þeirra og birtist strax; þú færð staðfestingu („Pingað: Jón ✔“). Þannig má pinga hvern sem
   er með ReelNotes opið, líka þá sem hafa aldrei skrifað athugasemd.
   **Ekki með ReelNotes opið?** Það má samt pinga viðkomandi: veldu hann í „Til:“ (þar eru
   allir sem hafa sést á netinu, skrifað athugasemd eða skipst á pingum við þig – og *Annað
   nafn…* fyrir nýtt nafn) eða skrifaðu @nafn. Pingið bíður og berst um leið og hann opnar
   ReelNotes; þú færð staðfestingu („Pingið barst núna til Jón ✔“). Ping eru líka sett í
   `_ReelNotes\_pings` í sameiginlegu möppunni, svo þau berast líka þótt þín tölva sé slökkt.
   **Eyða tilkynningum:** í bjöllunni er **×** á hverri tilkynningu og **Eyða öllum** efst.
   *Eldveggur:* í fyrsta skipti sem ReelNotes er opnað spyr Windows hvort það megi nota netið
   – veldu **Einkanet (Private)**. Ef ReelNotes er sett upp fyrir alla notendur (sem
   stjórnandi) gerir uppsetningin þetta sjálf. ReelNotes notar UDP-port 47811 á staðarnetinu.
2. Klipparinn lagar og hakar við **Lokið** við hverja athugasemd.
3. Þegar allt er lagað stendur „Allt lagað – tilbúið til samþykktar“ og sá sem ber ábyrgð
   smellir á **Samþykkt**. Allir sjá græna merkið strax.
4. Ef einhver skrifar nýja athugasemd eftir samþykkt opnast ferlið sjálfkrafa aftur.

## Skjákortið (GPU) – hraðari útflutningur og þjöppun
Hakaðu við **Nota skjákortið (GPU)** í *Stillingum* (eða í *Flytja út*-glugganum). Þá les
skjákortið myndböndin og kóðar útkomuna – NVIDIA (NVENC), Intel Quick Sync, AMD (AMF) eða Apple
VideoToolbox – sem er oft margfalt hraðara. ReelNotes prófar sjálft hvaða kort virkar og segir
frá því undir hakinu. Ef kóðunin á skjákortinu bregst er sjálfkrafa notaður örgjörvinn eins og
áður. Skráin getur orðið aðeins stærri við sömu gæði. Þjöppun í nákvæma stærð (t.d. Púls-borði
undir 2,5 MB) notar áfram örgjörvann, því þar þarf tvær umferðir.

## Uppfærslur
*Hjálp → Leita að uppfærslum…* ber útgáfuna saman við nýjustu útgáfu á GitHub
(github.com/Jonasunn/ReelNotes/releases). Ef ný er komin: **Sækja og setja upp**, svo
**Setja upp og endurræsa**. ReelNotes lokast (spyr fyrst ef klipping er óvistuð), nýja
útgáfan er sett upp og opnast sjálf. Það virkar með uppsetningarforritinu og ferðaútgáfunni á
Windows og með `.dmg` á Mac. Í sama glugga má haka við *Leita sjálfkrafa þegar ReelNotes
ræsist* (sjálfgefið af); þá lætur ReelNotes vita ef ný útgáfa er komin. Útgáfur sem voru settar upp á undan þessari (0.2.3 og eldri) kunna þetta
ekki, svo næstu útgáfu þarf að setja upp einu sinni handvirkt.
Ný útgáfa er gefin út á GitHub með því að búa til release með nýju númeri (t.d. `v0.3.0`);
þá smíðast uppsetningarskrárnar sjálfkrafa.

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
