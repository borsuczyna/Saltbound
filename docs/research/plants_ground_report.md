# Rośliny, ściółka i ziemia: raport badawczy

Data: 2026-12-20. Tylko research: w kodzie nic nie zmieniono.
To uzupełnienie [`trees_fire_report.md`](trees_fire_report.md). Tam są: palmy jako takie (port Flora ze swash), ścinanie, frondy po upadku, łupanie drewna i kamienia oraz ogień. Tu ich nie powtarzam.

Źródła: `Can we cut trees.mp4` i `The Most Realistic Game.mp4` (ten drugi nie ma roślin ani ziemi, tylko piasek, kamienie i muszle), a także `refs/swash` (commit 339d120).
Nowe klatki są w `B:\Saltbound_work\video_frames\plants\` (20 klatek pełnej rozdzielczości plus zestawienia 2×2 `quad_a..e.jpg`). Pozostałe klatki pochodzą z `video_frames\trees\` i `trees_sheets\`.

---

## 1. Co widać na filmie

### 1.1 Rośliny

| Roślina | Gdzie i jak wygląda | Klatki |
|---|---|---|
| **Palma kokosowa** (dorosła, 10–15 m) | Wzdłuż plaży, w gajach, pochylone ku wodzie. Pień w pierścienie, pióropusz 20+ frond. Z bliska frondy to **prawdziwa geometria listków** (wąskie paski, każdy listek osobno, wyraźne sylwetki pod niebo). W dali setki palm na horyzoncie, prawie na pewno impostory: są nieruchome i miękkie. Przy niskim słońcu frondy pod światło **świecą (transmisja)**. Mocne, ruchome cienie frond na piasku. | `plants/quad_a.jpg` (4,5 s; 5,5 s), `quad_c.jpg` (113–117 s) |
| **Młoda palma z suchymi frondami** | Niska, z **martwymi, brązowymi frondami zwisającymi do ziemi** obok zielonych. Suche frondy są palne (patrz raport o ogniu). | `quad_e.jpg` (164 s, 167 s, 175,5 s), `quad_d.jpg` (164 s, 171 s) |
| **Krzewy szerokolistne** (wyglądają na Scaevola / naupaka albo hibiskus lub sea grape z TreeGen) | 0,3–1,2 m. Rozety mięsistych, jajowatych liści na końcach pędów. Liście to **osobne karty lub mesh z wyciętym kształtem i ogonkiem**, jasnozielone, z połyskiem. Rosną kępami na granicy plaży i lasu oraz pojedynczo na piasku. Z dalszej odległości tworzą zwarty żywopłot. | `quad_b.jpg` (20 s, 80,5 s), `quad_e.jpg` |
| **Kępy trawy** | Na ciemniejszej ziemi pod palmami. Kępa ma kilkadziesiąt **źdźbeł jako geometria** (zielone z żółtymi końcami, rozłożone wachlarzowo). Podobne do marramu ze swash, ale zieleńsze i szersze. | `quad_e.jpg` (164 s, 167 s) |
| **Siewki i drobne rośliny** | Pojedyncze małe krzaczki na piasku w strefie przybrzeżnej. | `quad_b.jpg` (20 s), `quad_c.jpg` (117,2 s) |

**Nie widać:** paproci (swash je ma, ale tylko przy punkcie startu), pnączy morning glory, trawy morskiej (są w swash, film ich nie pokazuje), kokosów na ziemi ani w koronach, korzeni, mchu.

**Reakcja na gracza i obiekty:** nie widać, żeby krzewy lub trawa uginały się przy przejściu gracza albo kamienia. Odłupek przechodzi przez liście krzewu w `B_felling` bez ich ruchu. Woda: korona przewróconej palmy leży w przyboju (152 s) i frondy nie unoszą się widocznie na wodzie. Wiatr: delikatny ruch frond między klatkami, zgodny z wiatrem z TreeGen i swash.

**Rozmieszczenie:**
- Palmy stoją na samej plaży, w strefie, którą da się kopać (piasek z ripplami u stóp). To różnica wobec publicznej laguny swash, gdzie rośliny stoją tylko poza symulowanym kwadratem.
- Gęstość rośnie od wody w głąb lądu: pojedyncze palmy i siewki na piasku, potem gaj palm z krzewami i trawą na ciemniejszej ziemi, a w tle zwarty pas lasu.
- Pod palmami więcej ściółki i trawy, na otwartym piasku tylko pojedyncze krzewy.

### 1.2 Ściółka: gałązki, liście i inne obiekty na ziemi

- **Paski martwych listków palmowych** (10–40 cm, brązowo-szare, cienkie) leżą pod palmami w nieładzie, gęsto przy pniu i rzadziej dalej. Z bliska są to **osobne płaskie obiekty z cieniem kontaktowym**, a nie tekstura. `quad_a.jpg` (9 s), `quad_b.jpg` (20 s), `quad_e.jpg` (116,5 s).
- **Małe suche liście** (5–8 cm, brązowe, cętkowane) leżą pojedynczo na piasku i ziemi. **Da się je podnieść i podpalić** (64 s), więc te przy graczu są obiektami fizycznymi. `C_chips_quad.jpg`, `E_flame_quad.jpg`.
- **Całe suche frondy na ziemi** (długie, zakrzywione) i **patyki**. `quad_b.jpg` (80,5 s).
- **Polana i dryfujące drewno** z ogniska (fizyka sztywnych ciał).
- **Wióry** ze ścinania zostają na ziemi (patrz raport drzew).
- W „The Most Realistic Game” na plaży leżą tylko muszle i kamyki (ok. 276 s), czyli to, co nasz `scatter.glsl` już robi.

**Reakcja:** liście płoną i przenoszą ogień (129–133 s, 163–176 s). Nie widać, żeby fala zabierała ściółkę: ściółka leży powyżej zasięgu swash.

### 1.3 Ziemia zamiast piasku

- Pod gajem palm piasek przechodzi w **szarobrązową, ubitą ziemię** (piasek z próchnicą i ściółką). Brzeg strefy jest **miękki i plamisty**: przejście na 1–3 m, z plamami szumu, bez ostrej krawędzi. `quad_e.jpg` (116,5 s, 164 s, 167 s), `quad_c.jpg` (117,2 s).
- Na ziemi **nie ma ripple** (zanikają na granicy). Powierzchnia jest gładka z drobną fakturą, matowa, ciemniejsza od piasku (albedo mniej więcej 0,2–0,3 wobec 0,45–0,55 piasku). Pod roślinami jest dodatkowe zacienienie.
- **Nie widać:** błota, kałuż, odsłoniętych korzeni, kopania w ziemi, śladów stóp na ziemi. Ślady stóp są tylko na piasku (84,5 s, `quad_b.jpg`). Film nie pokazuje więc, czy ziemia się odkształca.
- Najpewniejsza technika na filmie: **maska materiału (splat) w shaderze terenu**. Ta sama geometria i oświetlenie, inny kolor, wygaszone ripple. Nic nie wskazuje na osobną symulację ziemi.

---

## 2. Co ma swash

| Temat | Pliki | Uwagi |
|---|---|---|
| Drzewa i krzewy offline (TreeGen) | `src/world/flora/*`, `tools/assets/flora.mjs`, assety w `public/assets/flora/` | Opisane w raporcie drzew. Gatunki: palmy, tamanu, hibiscus, sea grape, pandanus, creeper, fern. |
| **Reguły rozmieszczenia** | `src/world/scenes/lagoonFlora.ts` | Dart throwing gatunek po gatunku, wysokie pierwsze. Każdy gatunek ma `gap` (odstęp od pni), `layer` (canopy/ground), `likes(wood, shore, x, z)` (preferencja: metry w głąb lasu i od wody), `scale`, `lean` (palmy na skraju pochylone do wody do 0,4 rad) i `patches()` (sinusowa „plamistość” kęp). Paprocie tylko w zasięgu wzroku od startu. **Do bezpośredniego przeniesienia.** |
| Bake gruntu pod rośliny | `src/world/scenes/lagoon.wgsl` `scene_flora`, `lagoon_wood`, `scene_cover` | Tekstura 512²: x = grunt, y = odległość do brzegu, z = metry w głąb lasu, w = sadzone/nie. `cover.z` zacienia grunt pod roślinami, też poza shadow mapą. Las zaczyna się 13–24 m od wody. |
| Trawa (marram) | `src/world/life/marram.wgsl`, `scatter.wgsl`, `field.wgsl`, `Life.ts`, `docs/notes/life.md` | **Proceduralna w runtime**: kępy w siatce komórek z maks. 3 kandydatami, gęstość z szumu pokrycia, mniejsze przy kamieniach, frustum culling, indirect draw, LOD near/far. Liść to pasek z gięciem z pola sprężyn (wiatr i podmuchy). Cienie są liść po liściu do kaskad. Koszt 0,07–0,11 ms na 5090. **Najlepszy wzorzec dla trawy z filmu.** |
| Rośliny a kamienie i woda | `scatter.wgsl` (test kamieni: środek i 4 punkty na obwodzie), `algae.wgsl` (frondy kładą się na mapie solidów i na piasku) | Kępa nie wyrasta spod kamienia. Wodorosty leżą na ziemi. Brak uginania pod graczem. |
| Ziemia, gleba, ściółka | — | **Brak.** Na symulowanym kwadracie jest tylko piasek. Las jest poza kwadratem, rysowany jako `scene_far` z koroną drzew jako „gruntem” (`FarMap.canopy`). W `flora.wgsl` jest tylko „dark litter under it” jako kolor odbicia od dołu w oświetleniu liści. Brak obiektów ściółki (pozostało w „Limits” jako TODO: „wrack line … not in this module”). |
| Drewno na plaży | `catalogue.mjs` SCANS (`driftwood_log`, `driftwood`, `branch_crooked`) | Skany Poly Haven (CC0) jako bryły w puli ciał. Pływają (`sandContact.ts`: „Driftwood and balls float”). |

**Wniosek:** swash daje rośliny (offline z TreeGen plus trawa proceduralna w runtime) i reguły rozmieszczenia. **Ziemię i ściółkę musimy zrobić sami.** Mamy do tego dobre podstawy w naszym kodzie (rozdz. 3).

---

## 3. Jak to zrobić w Saltbound

Nasz stan:
- Wyspa z `src/world/island.rs` (promień 34 m, maks. 4,2 m, warstwy: odległość od brzegu → berm → wydmy → falowanie), `coast.rs` (odległość do linii wody, dodatnia w głąb lądu) i `dunes.rs` (7 wydm z kierunkiem wiatru).
- Siatka piasku ze swash (`shaders/sim/sand_grid/`, sloty z `shaders/common/sim_images.glsl`: `R32_SAND`, `RGBA16_SAND_STATE` = wilgoć, film, ripple, ubicie; `RGBA32_GROUND` = woda gruntowa; `RG32_ORIGIN` = wysokość pierwotna i odległość do brzegu).
- Drobny relief wokół gracza (`shaders/sim/sand_relief/`).
- Materiał plaży (bindingi 140 `uMinerals`, 141 `uSandRelief`, 142 `uRestHeight`; `shaders/terrain/sand_material.glsl`).
- Scatter drobiazgów `shaders/terrain/scatter.*`: komórki 0,32 m z hasha, w promieniu ok. 7 m, elipsoidy ray-castowane w billboardach, zakopywane przez depozyty (`burial` względem `uRestHeight`), cień kontaktowy.
- Heightfield GI, Rapier.

Koszty podaję szacunkowo dla RTX 5050 Laptop przy 1080p.

### 3.1 Mapa „ekologii” wyspy: wspólna podstawa

**Pomysł:** w generatorze wyspy liczymy na CPU, raz przy starcie, teksturę **`uGround`** (RGBA8, 1024² na 160 m, czyli 15,6 cm na texel, **4 MB**):
- **R = udział ziemi** (0 piasek … 1 ziemia),
- **G = gęstość ściółki** (liście, paski frond),
- **B = „las”** (metry w głąb, znormalizowane; steruje gęstością roślin i zacienieniem),
- **A = wilgoć bazowa i cień** (opcjonalnie).

Źródła w generatorze:
- `coast.rs` daje odległość od brzegu (jak `shore` w swash),
- `island.rs` daje wysokość ponad maksymalnym zasięgiem fali,
- `dunes.rs` daje strony nawietrzne i zawietrzne (ziemia i trawa po zawietrznej i za wydmami),
- nachylenie,
- szum plam (port `patches()` z `lagoonFlora.ts`).

Reguła wzorowana na swash: las i ziemia zaczynają się ok. 10–15 m w głąb od linii wody (na naszej małej wyspie raczej 8–12 m), ziemia gęstnieje pod koronami, a ściółka jest najgęstsza przy pniach.

Po posadzeniu drzew mapę **dopisujemy** stemplami: pod każdą palmą krąg ziemi plus ściółka (promień ok. korony, szum na brzegu). Wtedy ziemia jest dokładnie pod roślinami, jak na filmie, a usunięcie drzewa (ścięcie) może ją powoli „wyblakać” (opcjonalnie).

**Koszt:** 4 MB, generacja na CPU kilka ms (rayon). Jeden sampel w shaderach terenu, scatteru i GI.

### 3.2 Rośliny

**Technika na filmie:** offline grown (TreeGen, jak swash) dla palm i krzewów, proceduralna w runtime dla trawy (jak marram w swash), impostory w dali, wiatr w vertex shaderze, transmisja w liściach, cienie w shadow mapie.

**U nas:**
1. **Palmy, krzewy, paprocie:** port Flora ze swash (raport drzew, krok 1). Gotowe assety: `refs/swash/public/assets/flora/flora.bin.zst`, `leaves.ktx2`, `bark*.ktx2`, `src/world/flora/manifest.json`. Licencje: TreeGen MIT, Poly Haven CC0, swash MIT (nagłówek jak w `docs/swash_port.md`).
2. **Rozmieszczenie:** port `lagoonFlora.ts` do Rust (`src/world/flora_layout.rs`), z `likes(wood, shore)` liczonym z naszych `coast.rs` i `island.rs` plus `uGround`. Gatunki według warstw: palmy (gap 4–6 m, na skraju pochylone do wody), krzewy (pas na granicy plaży i lasu i pojedynczo na piasku), trawa (tylko tam, gdzie R > 0,4), siewki (rzadko na piasku). Na wyspie 34 m wychodzi realnie 30–80 palm, 100–300 krzewów i kilka tysięcy kęp trawy.
3. **Trawa:** port marramu (`life/scatter.wgsl`, `marram.wgsl`, `field.wgsl`) przestrojony na trawę tropikalną: szersze, zieleńsze źdźbła z żółtymi końcami, 20–40 na kępę, gęstość z `uGround.R × B`. Kępy nie wyrastają spod kamieni (test z naszej `RGBA16_SOLIDS` i `RGBA16_BODIES`, jak w swash) ani pod wodą (`RGBA32_WATER`). Swash mierzył 0,07–0,11 ms na 5090, u nas szacuję **0,3–0,5 ms** z cieniami.
4. **Interakcja z graczem i kamieniami** (na filmie jej nie ma, ale łatwo dodać): mała tekstura „ugięcia” 128² wokół gracza (8 m), do której compute wpisuje kapsułę gracza i ślady ciał z `RGBA16_BODIES_FINE`, z powrotem po ok. 1–2 s (sprężyna jak `field.wgsl`). Trawa i liście krzewów w vertex shaderze odchylają się od przeszkody. Kępa pod leżącym kamieniem jest „zgnieciona” (wysokość × 0,2). Koszt poniżej 0,02 ms.
5. **Cienie roślin to najtrudniejszy punkt.** Nasze cienie to raymarch heightfieldu, a film pokazuje wyraźne cienie frond na piasku. Proponuję **jedną shadow mapę dla roślin i ciał**: ortograficzną od słońca, 2048² D16 (8 MB), obejmującą ok. 60–80 m wokół kamery, LOD 1 roślin i trawę tylko blisko. Szacunek: **0,4–0,8 ms** render (palmy z listkami są gęste). Próbkują ją teren, woda, rośliny i scatter. Na dalekie korony, tak jak w swash `flora_crown` i `cover`: samocień korony i przyciemnienie gruntu z `uGround.B`.
6. **GI:** liście i pnie nie są w heightfieldzie, więc nie zasłaniają nieba w GI. Najtaniej przyciemnić ambient gruntu pod koronami z `uGround.B` (jak swash `cover.z`). Lepiej: korony jako „kopuły” wpisane do wysokości okludera w `gi_horizon.glsl` (jak swash `FarMap.canopy`, 512² r32f).

**Trudne:** wydajność palm z bliska (TreeGen LOD 0 to dziesiątki tysięcy trójkątów na palmę), stabilność TAA na cienkich listkach (swash rozwiązał to motion vectors i fazami, a my powinniśmy przenieść także ich podwójne liczenie wiatru „teraz” i „było”) oraz shadow mapa jako nowy system.

### 3.3 Ściółka: liście, paski frond, patyki, kokosy

**Technika na filmie:** blisko pojedyncze obiekty (płaskie, z cieniem), dalej najpewniej kolor w materiale gruntu (plamy). Liście przy graczu da się podnieść, więc są ciałami albo są „promowane” do ciał w chwili chwycenia.

**U nas (rozszerzenie istniejącego `scatter.glsl`):**
- Dodać rodzaje do `beachItem`: **pasek listka palmy** (cienki prostokąt 0,15–0,4 × 0,01–0,02 m, lekko zgięty), **liść** (5–8 cm, owalny, cętkowany), **patyk**, **kawałek łuski kokosa**. Gęstość z `uGround.G` zamiast stałej `0.21·G.beach.z`. Komórka 0,32 m wystarczy na liście, a dla pasków frond lepiej druga siatka 0,6 m z orientacją losową plus lekkim „wyrównaniem” do kierunku od pnia.
- **Render:** dzisiejsze elipsoidy ray-castowane w billboardzie nie oddadzą pasków. Paski i liście to **instancjonowane niskopoligonowe quady z alpha-test** (8–16 trójkątów, zgięcie w vertex shaderze, tekstura liścia z atlasu KTX2), rysowane w promieniu ok. 10–15 m. Dalej zostaje tylko kolor ściółki w materiale gruntu (3.4). Cień kontaktowy jak w `beachContact`. Do ok. 15 m to kilka do kilkunastu tysięcy instancji × 16 trójkątów, czyli **0,1–0,2 ms**.
- **Zakopywanie i przykrywanie:** istniejący mechanizm `burial()` (depozyt piasku przykrywa obiekt) działa bez zmian.
- **Promocja do fizyki:** gdy gracz chwyta lub kopie albo ciało uderza w komórkę, obiekt z hasha staje się ciałem Rapier (mała płytka lub kapsuła, gęstość 0,3, duży opór powietrza: liść spada wolno, wirując). Komórkę oznaczamy jako „zabraną” w małej masce bitowej `uLitterTaken` (R8 1024², 1 MB, albo hash-set w SSBO), żeby scatter jej już nie rysował. Liczba aktywnych ciał ograniczona do ok. 50, potem „zamrażanie” w statyczne instancje w buforze.
- **Woda:** komórki, przez które płynie woda (`RGBA32_WATER` głębokość > 2 cm i prędkość > 0,3 m/s), zmniejszają `uGround.G` (ściółka zmyta). W miejscu, gdzie woda się zatrzymuje (górna granica swash z ostatnich minut, mamy ją w `RGBA16_FOAM.w` „wet line”), rośnie ściółka i **linia wyrzutu (wrack line)** z wodorostów i patyków. Swash ma to w TODO. To wymaga, żeby `uGround` był teksturą GPU zapisywalną (compute co kilka sekund, a nie tylko bake z CPU).
- **Kokosy** (na filmie ich nie widać): przy palmie 0–4 kule (r ok. 0,12 m, 1,5 kg) jako ciała Rapier, które spadają przy ścinaniu lub uderzeniu w pień. Pływają (port `water_forces`).
- **Ogień:** `uGround.G` jest od razu **mapą paliwa ściółki** dla automatu z raportu o ogniu (rozdz. 3.6). Pojedyncze promowane liście mają swój texel stanu spalania.

**Trudne:** spójność tego samego obiektu między widokiem z hasha a ciałem fizycznym (pozycja i orientacja muszą się zgadzać w chwili promocji), zmywanie ściółki bez „migania” obiektów (gęstość jako próg na hash, który wygasza obiekty płynnie) i atlasy tekstur liści.

### 3.4 Ziemia zamiast piasku: materiał

**Technika na filmie:** splat w materiale terenu.

**U nas:**
- `sand_material.glsl` dostaje `soil = uGround.R` (a po 3.5 udział ziemi z symulacji). Mieszamy: albedo ziemi (szarobrązowe 0,18–0,28, z plamami próchnicy i jaśniejszymi ziarnami piasku w szumie), roughness wyżej, **ripple wygaszone** (`RGBA16_SAND_STATE.z × (1 − soil)`), mikrorelief grudkowaty zamiast ziarnistego. Ściółka z `uGround.G` jako **makro-plamy** (ciemniejsze i jaśniejsze plamy wzoru liści w tekstur-bombingu) dla dalszych odległości, gdzie scatter już nie rysuje.
- **Przejście:** `soil` z szumem fbm (3–5 m skali) i progiem `smoothstep`. Dodatkowo „height blend”: w zagłębieniach mikroreliefu ziemia wygrywa wcześniej niż na wypukłościach. Daje to plamisty brzeg jak na filmie.
- **Wilgoć:** ziemia ciemnieje mocniej niż piasek przy tej samej wilgoci i schnie wolniej. Przy nasyceniu > 0,8 wygląd **błota**: ciemne, z filmem wody i połyskiem. Mamy już warstwę filmu w `sand_material`.
- **GI:** `gi_surface.glsl` musi czytać to samo albedo, inaczej odbite światło spod gaju będzie za jasne.

**Koszt:** kilka sampli i ALU w materiale, **poniżej 0,1 ms**.

### 3.5 Ziemia w symulacji (kopanie, ślady, woda)

Film tego nie pokazuje, ale u nas piasek to rdzeń gry, więc ziemia musi się zachowywać inaczej niż piasek.

**Propozycja:**
- **Nowy kanał w siatce piasku: udział ziemi w kolumnie przy powierzchni** `R16_SOIL` (para ping-pong jak `R32_SAND`; 2048² × 2 B × 2 = **16 MB**) albo grubość warstwy ziemi na piasku.
  - Wersja 1 (prostsza): **udział (frakcja)** przenoszony razem ze strumieniem piasku. Strumień na ścianie jest już liczony raz dla obu stron (zachowanie masy w `sand_evolve_flux.glsl`), więc frakcję bierzemy z komórki „pod wiatr” (upwind). Mieszanie przy usypywaniu wychodzi samo.
  - Init: z `uGround.R` (bake z generatora).
- **Prawo (`sand_law.glsl`):** dla ziemi większa kohezja (c ok. 2–10 kPa wobec ok. 0,1–1 kPa dla wilgotnego piasku) i wyższy kąt stoku (ściany dołu stoją pionowo, gdy ziemia jest wilgotna). Do tego **dużo mniejsza erodowalność przez wodę**: próg naprężenia ścinającego około 5× wyższy, więc fala nie rozmywa ziemi tak jak piasku. Mniejsza przepuszczalność w `sand_ground_soak/seep` (woda stoi dłużej, tworzą się kałuże i błoto).
- **Drobny relief i ślady** (`sand_relief/*`): dla ziemi odcisk jest **ostrzejszy** (brak osypywania, mały wał), a przy błocie głębszy. Ziemia się nie „zsypuje” w ślad, więc odcisk zostaje długo. Wygładzanie śladów przez wodę (zadanie z innej listy użytkownika) dla ziemi powinno być około 5× wolniejsze.
- **Kopanie:** narzędzie zabiera mieszankę (inwentarz „piasek” i „ziemia” osobno albo jedna wartość z frakcją). Wysypana ziemia ma swój kolor. Pod cienką warstwą ziemi (10–30 cm na naszej wyspie) jest piasek: kopanie odsłania jasny piasek, co wygląda dobrze i realnie.
- **Korzenie** (na filmie ich nie ma): przy kopaniu blisko pnia w promieniu ok. 1–1,5 m dno dołu dostaje „zatrzymanie” (twardy obszar, jak `sandFrozen` dla stałych ciał) i dekor korzeni (cylindry lub krzywe w meshu palmy, widoczne dopiero po odkopaniu, czyli rysowane z testem `burial`). Opcjonalnie.

**Koszt:** jeden kanał i trochę ALU w `sand_evolve`, czyli **poniżej 0,05 ms** (kafle śpią). Pamięć 16 MB. **Trudne:** zgodność z drobnym reliefem (relief trzyma tylko wysokość, frakcję trzeba by tam albo powielić, albo przyjąć z siatki głównej, co wystarczy przy 7,8 cm), strojenie, żeby ziemia nie wyglądała jak „ciemny piasek” (kluczowe są kohezja i ostre krawędzie wykopu) oraz readback do kolizji gracza (CPU mirror wysokości bez zmian).

---

## 4. Podsumowanie kosztów (1080p, RTX 5050 Laptop, szacunki)

| Element | GPU / klatkę | Pamięć | Skąd brać |
|---|---|---|---|
| Mapa ekologii `uGround` | ~0 (bake CPU, zapis GPU co kilka s) | 4 MB | nowe, reguły z `lagoonFlora.ts` / `lagoon.wgsl` |
| Palmy i krzewy (port Flora) | 1–2 ms | ~30–60 MB (geometria i tekstury, impostory 12 MB na gatunek) | `refs/swash/src/world/flora/*`, `public/assets/flora/*` |
| Shadow mapa roślin | 0,4–0,8 ms | 8 MB | nowe (wzór: swash `SunShadow` i rysowanie flory do kaskad) |
| Trawa | 0,3–0,5 ms | 2–4 MB | `refs/swash/src/world/life/{scatter,marram,field}.wgsl` |
| Pole ugięcia gracza i kamieni | <0,02 ms | 0,1 MB | wzór `life/field.wgsl` |
| Ściółka blisko (instancje) | 0,1–0,2 ms | atlas liści ~2–4 MB | rozszerzenie `shaders/terrain/scatter.*` |
| Ziemia w materiale | <0,1 ms | — | `shaders/terrain/sand_material.glsl` |
| Ziemia w symulacji | <0,05 ms | 16 MB | `shaders/sim/sand_grid/*` (ported), `sand_relief/*` |
| **Razem** | **~2,5–3,8 ms** | **~70–100 MB** | |

To dużo jak na 16,6 ms przy symulacji wody i piasku. Pokrętła jakości (w swash `Quality.flora`): odległości LOD, udział trawy, cienie roślin tylko blisko (cascade 0) i rozdzielczość shadow mapy.

---

## 5. Kolejność i powiązanie z planem drzew i ognia

Plan z `trees_fire_report.md` (rozdz. 4): 1 flora → 2 drewno i łupanie → 3 kamień → 4 ścinanie → 5 frondy → 6 ogień v1 → 7 ogień v2.

1. **Mapa ekologii `uGround` i materiał ziemi** (3.1, 3.4). Tanie, od razu zmienia wygląd wyspy i daje dane do rozmieszczenia. Robić **przed** krokiem 1.
2. **Shadow mapa dla roślin i ciał** (3.2 p. 5). Warunek konieczny, żeby palmy nie wyglądały jak wklejone. Równolegle z krokiem 1.
3. **Port Flora z regułami rozmieszczenia** (krok 1 planu drzew) na naszej wyspie, z `uGround`.
4. **Trawa** (port marramu) i **pole ugięcia gracza i kamieni**.
5. **Ściółka blisko i promocja do fizyki** (3.3). Potrzebna przed ogniem v1, bo liść to podpałka.
6. Kroki 2–6 planu drzew (drewno, kamień, ścinanie, frondy, ogień v1).
7. **Ziemia w symulacji piasku** (3.5) razem z wygładzaniem śladów przez wodę (to samo miejsce w kodzie, `sand_evolve` i `sand_relief`).
8. **Zmywanie ściółki i wrack line, `uGround` jako mapa paliwa** razem z ogniem v2 (krok 7 planu drzew).
9. Opcjonalnie: korzenie, kokosy, liście opadające z koron.
