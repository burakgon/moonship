# Moonship’te ajanlar arası konuşma ve iş paylaşımı

13 Aralık 2026 · Araştırma, ürün kararı ve uygulama planı

**Bir ajan adı yeni bir Helper açar.** `@numara` aynı konuşmaya döner. Kullanıcı ve açan ajan soru sorabilir, iş verebilir ve gelen cevabı tartışabilir. Aynı karta istenildiği kadar yeni mesaj gönderilebilir. Her tur için bir sonuç kaydı vardır. İş bitince panel açık kalır. Başka panelde çalışan kullanıcının odağı değişmez.

Bu sayfa uygulamanın kısa yolunu, kararlarını ve doğrulamayı içerir. [Karşılaştırmanın ayrıntılı kaynak dosyasında](agent-communication-sources.md) iki ürünün sürümlerini, çağrı zincirlerini ve yarış durumlarına ait testleri satır bağlantılarıyla inceleyebilirsiniz.

## Bir dakikada iş akışı

1. Ajan `moonship agents --json` çağırır. Başlatılabilir programlar ile çalışan ajanlar ayrı listelenir. Bir programın hesabı, modeli, kotası ve ağ bağlantısı hakkında ispatlanmamış bir iddiada bulunulmaz.
2. Örneğin Claude, Codex’e “Bu iki test hangi hatayı kaçırıyor?” diye sorar. Sadece soruyu ve gerekli bağlamı iletir. Codex, Claude’un altındaki gerçek bir Helper’da çalışır. Kullanıcı satırı seçerse soru ve sonucu kartta görür. Açılış odağı değiştirmez.
3. Claude isterse aynı anda Pi’ye ikinci bir soru sorar. Her cevap kendi makbuzuna yazılır. İlk bitenin cevabı diğer soruya taşınamaz. Bekleme süresi aşılırsa Claude aynı makbuzla devam eder.
4. Codex bir sınır durumunu netleştirmek için görüşmeyi duraklatırsa Claude, `moonship reply` ile o sorunun makbuzuna yanıt verir. Ardından aynı `@7` adresine test dosyasını değiştirmek üzere bir görev atar. Codex kendi Helper’ından bir başka ajana danışabilir. Her ilişki Sidebar’da açıldığı dalda görünür.
5. Kullanıcı Codex kartını açıp “İki istek aynı anda gelirse?” diye yazabilir. İş sürüyorsa mesajı sıraya girer. Sonraki mesaj için yeniden Ask seçili gelir. Tamamlanan görevin düzenleme izni yeni soruya taşınmaz.
6. Ana ajan sonucu kendi kontrolleriyle doğrular. Kullanıcının olağan terminaline, açık kabuğuna veya bir izin sorusuna otomatik metin basılmaz.

```sh
moonship agents --json
moonship ask --json codex "Tekrar denemede aynı sipariş iki defa oluşabilir mi?"
moonship ask @7 "İlk yazma tamamlanmadan ikinci istek gelirse ne olur?"
makbuz=$(moonship assign --async --key orders-test @7 "Yalnız tests/orders.rs içinde bu yarışı test et.")
moonship answer "$makbuz" --timeout 30
moonship history "$makbuz" --json
```

İlk `ask` çağrısının döndürdüğü `terminal` değerini 7 yerine yazın. `id` tek bir turun makbuzudur. Bu örnekteki `orders-test` aynı gönderimin tekrarında kullanılır. Farklı bir iş için yeni bir anahtar seçin. `--model` ilk çağrıda modeli sabitler. Metni süreç argümanlarından uzak tutmak için son argümana `-` verip standart girdiden iletin. İstekler seçilen sağlayıcının hesabını, ağını ve kotasını kullanır.

## Araştırmanın dayanağı

Karşılaştırma Moonship [0.1.13 kaynak ağacı](https://github.com/burakgon/moonship/tree/8b7f0bc4c39f26927b92837168cc3fd282207a42), [T3 Code ağacı](https://github.com/pingdotgg/t3code/tree/1aeee2d73bea54fbc15c2e31d7f5b6cb47174e5d) ve [Stably Orca ağacı](https://github.com/stablyai/orca/tree/3cb0cd18805532028fb646e33a510a418ea6ae4d) üzerinde yapıldı. Kod kanıtı, ürünün o derlemede hangi koşullarda çalışabildiğini gösterir. Özelliklerin her kullanıcıda açık olduğunu ya da bu iki uygulamayla canlı görev çalıştırıldığını göstermez.

| İş | T3 Code | Orca | Moonship 0.1.13 başlangıcı ve karar |
|---|---|---|---|
| Hangi ajanı çağırabilirim? | [Yetenek sorgusu](https://github.com/pingdotgg/t3code/blob/1aeee2d73bea54fbc15c2e31d7f5b6cb47174e5d/apps/server/src/mcp/OrchestratorMcpService.ts#L3072-L3193) çağıranın projesini, devre dışı bırakılan sağlayıcıları, modelleri ve kısıtları hesaba katıyor. | [Kurulu program, açık ajan ve geçmiş](https://github.com/stablyai/orca/blob/3cb0cd18805532028fb646e33a510a418ea6ae4d/docs/site/content/docs/cli/reference.mdx#L268-L302) ayrı işlemler. | [Agent::found](https://github.com/burakgon/moonship/blob/8b7f0bc4c39f26927b92837168cc3fd282207a42/crates/moonship/src/agents.rs#L324-L383) ayar klasörüyle de doğru dönüyor. Paylaşılan Skill, kurulu olmayan OpenCode için de güncel görünebilir. Yeni listede çalıştırılabilir dosya aranır. |
| Bir danışma nereye bağlı? | [Sağlayıcının açtığı ve T3’ün açtığı alt konuşmalar](https://github.com/pingdotgg/t3code/blob/1aeee2d73bea54fbc15c2e31d7f5b6cb47174e5d/docs/user/subagents.md#L1-L21) izin ve etkileşim açısından ayrılıyor. | [Run, Task ve Dispatch](https://github.com/stablyai/orca/blob/3cb0cd18805532028fb646e33a510a418ea6ae4d/docs/site/content/docs/cli/orchestration.mdx#L9-L67) bir işin hangi denemeye ait olduğunu koruyor. Kılavuz deneysel panelin kısıtını da belirtiyor. | [İç içe Helper, kart ve odak](https://github.com/burakgon/moonship/blob/8b7f0bc4c39f26927b92837168cc3fd282207a42/crates/moonship/tests/e2e.rs#L3350-L3577) zaten var. Makbuzu yerleşimden bağımsız tut. Paneli Tab’a taşıyınca yanıtı alacak ajan değişmesin. |
| Bitiş nasıl bilinir? | [Sözleşme](https://github.com/pingdotgg/t3code/blob/1aeee2d73bea54fbc15c2e31d7f5b6cb47174e5d/packages/contracts/src/orchestratorMcp.ts#L171-L224) ayrı istek kimliği ve iptal etmeden bekleme tanımlıyor. | [Gönderim](https://github.com/stablyai/orca/blob/3cb0cd18805532028fb646e33a510a418ea6ae4d/src/main/runtime/agent-conversations/agent-conversation-send.ts#L29-L96) ve [yanıt kanıtı](https://github.com/stablyai/orca/blob/3cb0cd18805532028fb646e33a510a418ea6ae4d/src/main/runtime/agent-conversations/agent-conversation-wait-verdict.ts#L20-L142) ayrı. Bir konuşma değişmiş veya eşleşme belirsiz olabilir. | [wait](https://github.com/burakgon/moonship/blob/8b7f0bc4c39f26927b92837168cc3fd282207a42/crates/moonship/src/core.rs#L854-L865) süreç çıkışını bekliyor. [status](https://github.com/burakgon/moonship/blob/8b7f0bc4c39f26927b92837168cc3fd282207a42/crates/moonship/src/core.rs#L1802-L1868) bir Terminal’e tek satır seçiyor. Soruyu cevapla birleştiren ayrı kayıt gerekli. |
| Ana ajan meşgulse | [İki sonucun birikmesi ve birinin okunması](https://github.com/pingdotgg/t3code/blob/1aeee2d73bea54fbc15c2e31d7f5b6cb47174e5d/apps/server/src/orchestration-v2/story/specs/delegated-completion.story.ts#L40-L83) ayrı sınanıyor. | [Posta işaretçisini yazarken çıkan yarışlar](https://github.com/stablyai/orca/blob/3cb0cd18805532028fb646e33a510a418ea6ae4d/src/main/runtime/orchestration/mailbox/terminal-pointer/mailbox-pointer-enter-typing-race.test.ts#L75-L148) bildirimin bile riskini gösteriyor. | [write](https://github.com/burakgon/moonship/blob/8b7f0bc4c39f26927b92837168cc3fd282207a42/crates/moonship/src/core.rs#L633-L647) programın girişine bayt veriyor. Danışmada sadece bekleyen komuta cevap ver. Sonuçları ana ajan daha sonra tekrar okuyabilsin. |
| Kim cevap verebilir? | [Dış istemci izinleri](https://github.com/pingdotgg/t3code/blob/1aeee2d73bea54fbc15c2e31d7f5b6cb47174e5d/docs/user/outside-agents.md#L27-L40) ayrı tanımlı. | [Supervised worker](https://orca.dev/docs/cli/orchestration) aktif atamayla ilişkilendiriliyor. | [Owner](https://github.com/burakgon/moonship/blob/8b7f0bc4c39f26927b92837168cc3fd282207a42/crates/moonship/src/core.rs#L716-L731) süreç ağacını biliyor. Sokete bağlanan sürecin gerçek Terminal’ini Core bulsun. Odak, başlık ve ortamdan gelen sayı tek başına yanıt yetkisi vermesin. |

### Tekrar eden sorunlardan çıkardığımız sınamalar

[T3 #16900](https://github.com/pingdotgg/t3code/issues/16900) sağlayıcının alt ajanı bitse de ana konuşmanın boşta kaldığını, [#17512](https://github.com/pingdotgg/t3code/issues/17512) delege edilen işin çalışıyor göründüğünü bildiriyor. [Orca #58171](https://github.com/stablyai/orca/issues/58171) gizli bir çalışma kopyasındaki ajanı listenin kaçırmasını anlatıyor. Bunlar kullanıcı raporlarıdır. Bugünkü sürümlerde aynı hataların sürdüğüne kanıt saymadık. Bunlardan üç sınama çıkıyor. Ana ajan başka iş yaparken cevap korunmalı. Sağlayıcı sonuç vermeden çıkarsa iş sonsuza kadar beklememeli. Katlanmış dalın ajanları dizinden silinmemeli.

## Mimari ve uygulama sırası

Her aşamada önce dışarıdan gözlenebilir ilk başarısız örneği kur, en küçük doğru uygulamayı yaz ve komutu yeniden çalıştır. Davranışı CLI, gerçek Terminal ve App’in Helper kartı üzerinden doğrula. Testlerde yalnızca üçüncü taraf programları yerel eşdeğerlerle değiştir. Ayrı canlı denemelerde aynı komutu gerçek sağlayıcılara gönder.

### 1 · Keşif

- Ajan adlarını tek katalogdan üret. Başlangıç kancası, komut, Skill ve panel aynı kaynağı kullansın. Yalnız ayarları kalmış programı ayrı göster. Geçersiz, göreli veya çalışamayan adayı otomatik başlatma. Listeyi okumak bir model çağırmamalı.
- Çalışan ajanları Core’daki tüm canlı Terminal’lerden çıkar. Çıkmış işin ekranda kalan Done kaydı ile gerçekten çalışan ajanı ayır. Tahmini Status açıkça işaretlensin. Görünen başlık, dosya yolu ve son mesajı varsayılan envantere ekleme.
- Başarı ölçüsü, ayar dizini, Paylaşılan Skill, çalışmayan dosya, gerçek program, dinleyici ve kapanmış Terminal kombinasyonlarının her birinde doğru sonucu almaktır.

### 2 · Tek Helper’da devam eden konuşma

- CLI çağıranı ve hedefi belirtir. Core üst Terminal’i doğrular, makbuz üretir, tek bir alt Terminal açar ve kayıtla ilişkilendirir. Soru sağlayıcıya standart girdiden gider. Panel başlığına, sağlayıcı argümanlarına ve kabuk komut dizgesine eklenmez.
- Helper çalışırken kendi durumunu raporlar. Kullanıcı kartı sonradan açabilir. Sağlayıcının nihai cevabı ancak doğru işlemden alındığında ve çıktı sözleşmesine uyduğunda kayda geçer. İş bittikten sonra cevap okunabilir kalır.
- Aynı anahtarı aynı istekle tekrar göndermek eski makbuzu verir. İçeriği değiştirmek açık hata vermeli. Bekleyen komutun süresi dolduğunda başka bir komut aynı makbuzu okuyabilmeli.
- Başarı ölçüsü, iki eşzamanlı soru ters sırada bittiğinde odak, cevap, sahip ve görünür Helper eşleşmelerinin korunmasıdır.

### 3 · Sağlayıcılar

| Program | Girdi ve yetki tercihi | Başarı kanıtı |
|---|---|---|
| [Codex](https://developers.openai.com/codex/noninteractive/) | `exec`, geçici konuşma, salt okunur çalışma alanı, standart girdi | Başarılı çıkış ve boş olmayan son mesaj. İlerleme ayrı kanaldadır. |
| [Claude Code](https://code.claude.com/docs/en/headless) | `-p`, sınırlı araçlar, JSON sonuç | Başarılı `result` kaydı, boş olmayan cevap ve reddedilmiş izin bulunmaması. |
| [Pi](https://github.com/earendil-works/pi/blob/f57c8ff7fce3cfa75ac9a3deaf2acb58e5fe4945/packages/coding-agent/docs/json.md) | JSON olayları, geçici konuşma, okuma araçları | Son asistan mesajındaki metin, başarılı bitiş ve tamamlanan otomatik işlemler. Düşünce ve araç çıktısı alınmaz. |
| [OpenCode](https://github.com/anomalyco/opencode/blob/f4e363c8295fa90a03dddc451882fffe8fbce357/packages/opencode/src/cli/cmd/run.ts#L668-L779) | `run`, JSON akışı, plan modu, sınırlandırılmış izinler | Son adımın metni ve bitiş olayı birlikte gelir. Hata olayı başarıyı engeller. |

Her program için boş çıktı, başarısız çıkış, çok uzun yanıt ve kontrol karakterlerini sına. JSON kullanan üç programda geçersiz kayıtları da dene. Hata durumunda başka hesaba otomatik geçme. Kimlik doğrulama ve izin kararını kullanıcı verir. Sağlayıcı ayarları, proje talimatları ve dış hizmetleri kendi güven alanlarında kalır.

### 4 · Canlı ajanlar ve iç içe danışma

- Moonship üzerinden açılmış konuşma, açan Terminal’e ve karttaki kullanıcıya açıktır. Normal etkileşimli CLI, bir kabuk ya da başka bir Terminal’in konuşması `status-only` olarak görünür. Bu durumda programın adı yeni bir Helper başlatır. Başka bir Terminal aynı makbuza yanıt veremez.
- İç içe dal derinliğini ve eşzamanlı işi sınırla. Üst ajan iptal ederse sırf panel komşusu olduğu için başka işi sonlandırma. İzin isteyen ajana otomatik onay gönderme.
- Başarı ölçüsü, aynı Helper’ın tekrar soru alması, aynı konuşmaya görev atanabilmesi, cevabın doğru çağırana dönmesi ve aynı makbuzun farklı bir cevapla değiştirilememesidir.

### 5 · Çökme, sürüm değişimi ve maliyet

- [ADR 4](adr/0004-status-from-protocols-and-hooks-never-the-screen.md) gereği ekrandan çıkarım yapma. [ADR 5](adr/0005-keeper-holds-terminals-core-and-keeper-hand-off.md) gereği Keeper’a iş mantığı koyma. Kayıtları Core’un Keeper’a devrettiği veride taşı. [ADR 6](adr/0006-resume-only-known-agents-own-commands.md) gereği Mac yeniden başladığında eski soruyu ücretli bir sağlayıcıda tekrar yürütme.
- Beklerken Core’u düşür. Sonra çalışan işin ortasında Handoff yap. Soru ve cevap kaybını, çift açılışı, ayrı işin iptalini ve kalıcı geri yükleme dosyasına soru sızmasını kontrol et.
- Sınırları iki tarafta uygula. Soru, cevap ve kayıt sayısı sınırlı olsun. Boşta sorgu yapan bir arka plan süreci ekleme. [ADR 1](adr/0001-rust-and-the-os-only.md) gereği ilave bağımlılık ve sürüm boyutunu ölç.

## Kart, sıra ve ortak çalışma

[T3’ün alt konuşmasında](https://github.com/pingdotgg/t3code/blob/1aeee2d73bea54fbc15c2e31d7f5b6cb47174e5d/docs/user/subagents.md#L5-L21) açıkça verilen görev kendi yazma alanına ve yetki sınırına sahip. [T3’ün takip mesajları](https://github.com/pingdotgg/t3code/blob/1aeee2d73bea54fbc15c2e31d7f5b6cb47174e5d/docs/user/composer.md#L38-L50) ile [Orca’nın sohbet kuyruğunda](https://github.com/stablyai/orca/blob/3cb0cd18805532028fb646e33a510a418ea6ae4d/docs/site/content/docs/agents/native-chat.mdx#L96-L104) çalışan tura müdahale etmek ve mesajı sonrasına bırakmak ayrı eylemler. Moonship ilk sürümde sırayı korur. Bu seçim, iki düzenlemenin tek bir Helper’da birbirinin önüne geçmesini engeller.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/agent-conversation-dark.png">
  <img src="images/agent-conversation-light.png" alt="Claude Code’un Codex’e soru ve görev gönderdiği, kullanıcının üçüncü mesajı yazdığı Helper kartı">
</picture>

*Paketlenmiş uygulamada örnek verilerle alınan görüntü. Ayrı satırlarda görev sahibi ve kullanıcının takip sorusu görünüyor.*

| Kullanıcının yaptığı | Uygulamanın gösterdiği ve yaptığı |
|---|---|
| Ajan kendi başına başka görüş ister | Başlığa bir Helper kısayolu eklenir. Sidebar’da açan ajanın altına bir satır gelir. Aktif Pane ve imleç yerinde kalır. |
| Kullanıcı kendisi başlatır | **Agents** bölümünde açık bir görüşmeye döner veya **New task** ile bir program seçer. **Ask** ile soru, **Task** ile dosya düzenleme izni içeren görev yollar. Shift+Return satır ekler, Return gönderir. Escape önce seçiciyi, ardından mesaj alanını kapatır. |
| Karta bakar | Gönderen, hedef, tur, izin, yanıt ve süre ayrı görünür. Alt görüşme açıldığında bağlantılı `@numara` o kartı gösterir. “Done” görev çağrısının yanıt verdiğini belirtir. Dosya değişikliği ve test sonucu ayrıca kontrol edilir. |
| Takip mesajı yazar | Ask danışır. Task o görev için düzenlemeye izin verir. Tab veya başlık düğmesi seçimi değiştirir. Return gönderir. İş bitince gelen yanıt taslağı silmez. Yapıştırılan birden fazla satır kullanıcı gönderene kadar tek taslaktır. |
| İş sürerken yazar | Mesaj ayrı makbuzla bekler. Başarıda en eski bekleyen mesaj başlar. Ctrl-N ile sıradaki mesajı seçer. Ctrl-X ile kaldırır. Ctrl-E ile kuyruktan geri alır, değiştirir ve Return ile yeni bir makbuzla sona yollar. Ctrl-U ile önceki taslağına döner. |
| Yardımcı açıklama ister | Kart “Blocked” gösterir. Reply alanı, Ask veya Task kapsamını ve yetkiyi gösterir. Yanıt aynı kapsamda devam eder. Açıklamayı başka biri verirse yarım yanıt Ask olarak korunur. Önceki taslak Ctrl-U ile geri gelir. |
| İşi durdurur | Ctrl-C o turu ve ona bağlı etkin alt işleri durdurur. Önceden yapılan dosya değişiklikleri kalır. Hata, durdurma veya açıklama sorusu kuyruğu duraklatır. Bekleyenler incelendikten ve soru çözülünce Ctrl-R ilk mesajdan devam ettirir. |
| Kartı saklar veya kapatır | Dışarı tıklamak veya ⌘W kartı gizler. “Close Terminal” ya da `moonship close 7` o Helper’ı sonlandırır. `--helpers` bütün alt dalı da kapatır. Tamamlanan sonuçlar makbuzla okunabilir. |

### Ajanların çalışma sözleşmesi

- [Keşif](../crates/moonship/src/directory.rs) kurulu program ve canlı konuşma bilgilerini birleştirir. `available` o kullanıcının çalıştırabileceği dosyanın bulunduğunu, `config-only` yalnız ayar izi bulunduğunu, `missing` ikisinin de bulunamadığını anlatır. `accepting` çağıranın devam edebileceği Helper’ı belirtir. Dışarıdan çağrılarda listelenen `parent` kimliği ayrıca gerekir. Hiçbir tespit ücretli bir sağlayıcı yoklaması yapmaz.
- Claude Code ve Codex için kurulu başlangıç kancaları ilk program listesini verir. [Skill 7](../crates/moonship/skills/moonship-v7.md) dört aracın da yeni listeyi okumasını ve açık konuşmaya geri dönmesini tarif eder. Kullanıcının düzenlediği veya daha yeni bir Skill otomatik değiştirilmez. Normal ajanlarda tam kurulum `moonship skill setup` veya “Set Up Agents…” üzerinden yapılır. Moonship’in açtığı danışma kartları gerekli bilgiyi doğrudan alır.
- [Core](../crates/moonship/src/core/conversations.rs) soketin işlem kimliğinden gerçek Terminal’i bulur. Bir süreç `MOONSHIP_TERMINAL` değerini değiştirerek başkasının konuşmasını devralamaz. Ayrı süreç ağaçlarında, gerçekten bilinen açıcı numarası için `--parent` desteklenir. Sonucu bildirecek süreç, Helper’ın kendi ana programıdır. Aynı macOS kullanıcısının diğer yerel programlarına karşı bir güvenlik sınırı vaat edilmez.
- [Komutlar](../crates/moonship/src/consult/command.rs) sonucu bekleyebilir veya `--async` ile hemen makbuz verebilir. Çıkış kodu 0 başarı, 1 hata veya iptal, 2 bekleme süresinin sonu, 3 açıklama veya sıra müdahalesi anlamına gelir. Varsayılan bekleme 120 saniye. `--timeout 0` anlık sonucu verir. Aynı anahtar ve aynı istek kayıt saklandığı sürece aynı turu döndürür.
- [Sağlayıcı çalıştırıcısı](../crates/moonship/src/consult/provider.rs) son mesajları ve yanıtları her yeni çağrıda bağlam olarak gönderir. Başladıktan sonra durdurulan veya başarısız olan işler için kısmi değişiklik uyarısı ekler. Çalışmadan sıradan çıkarılan mesajları atlar. Her tur ayrı CLI çalıştırır. Görüşme görünür mesajlar, dosyalar, çalışma klasörü ve seçili model üzerinden devam eder.
- [Gelen kutusu](../crates/moonship/src/core/conversations.rs) açan Terminal’e aittir. `moonship inbox --json` okunmamış sonuçları, duraklatılan mesajları ve bekleyen soruları listeler. `history` göz atar. `answer` alınan sonucu okundu işaretler. Açan Terminal’in dışında sıra işlemleri, yanıt ve gelen kutusu için `--parent` ile o numara gerekir. Bir Terminal başka birinin numarasını bildiremez. Otomatik tuş gönderilmez.
- `reply MAKBUZ "lib.rs ile sınırla"` açıklama sorusunu yanıtlar. İlk makbuz `clarified` olur. Devamın yeni makbuzu vardır. İlgili görev, klasör ve üst ajanın güncel yetkisi kontrol edilir. Kartı kullanan insan yanıtladığında sonuç yine ilk ajanın gelen kutusuna döner. `cancel MAKBUZ` turu, `unqueue MAKBUZ` henüz başlamamış bir mesajı kaldırır. `resume-queue MAKBUZ` ilk bekleyenden başlayarak kuyruğu sürdürür.
- Otomatik alt çağrı için sağlayıcının nihai yanıtı o çalıştırmanın rastgele işaretini ve tek bir eylemi taşımalıdır. `ask`, `assign` veya `reply` hedefle birlikte `message` alır. `clarify` yalnızca soruyu taşır. Kısmi akış, ekran, soru işareti ve alıntılar eylem başlatmaz. İş doğrudan Helper üzerinden yürür. Üst ajana alt ajanın adı, adresi ve sonucu geri verilir.
- Yetki devri sadece mevcut görevde ve aynı çalışma klasöründe olur. Bir soru üzerinden alt ajana değişiklik emri verilemez. Konuşma metninden yetki çıkarılmaz. Codex görevde `workspace-write` ile, Claude ve Pi düzenleme araçlarıyla, OpenCode sınırlı `build` moduyla çağrılır. Antigravity CLI (`agy`) görevde düzenlemeleri kabul eder, danışmada plan moduyla çalışır. Komut, MCP ve URL araçları kapatılır. Bunlar sağlayıcıların kendi araç sınırlarıdır. Ortak bir işletim sistemi yalıtımı sağlamazlar. Özel bağdaştırıcılar çalıştıran kullanıcı kadar yetkilidir.
- Ayrı ajanlar aynı klasörde çalışabilir. Ortak işi başlatan ajan dosya sorumluluklarını ayırmalı, bağlantılı işleri sıraya koymalı, değişiklikleri ve testleri kendisi doğrulamalıdır. Bir cevap alınması işin doğru yapıldığını tek başına kanıtlamaz.

### Bilinçli kapsam kararları

| Karar | Gerekçe ve sınır |
|---|---|
| Mevcut Helper kartı, mevcut Sidebar | Yeni çalışma alanı, görev panosu veya zorunlu ayar eklenmedi. Uzun süreli iş takibi için konuşmanın açık kalması gerekir. |
| Yerel komut ve sağlayıcıya verilen küçük bir istek biçimi | Matt’in alternatif arayüz çalışmasında her sağlayıcı için ayrı MCP sunucusu ve Pi eklentisi, ayrıca her araca kabuk erişimi verme seçenekleri incelendi. Tek biçim için yeni süreç yöneticisi veya otomatik kabuk izni gerekmiyor. Model biçimi izlemeyebilir. Ajanın alt çağrıyı gerçekten yapıp yapmadığı Helper ağacında görünür. |
| Yakın geçmiş ve sınırlı kaynak kullanımı | Mesaj başına 16 KiB, yanıt başına 64 KiB, önceki konuşma çiftleri için 128 KiB ayrılır. Canlı Core toplam 64 tur tutar. Açık işler, yaşayan açıcıların okunmamış sonuçları ve her açık Helper’ın adresi korunur. Önce kapalı görüşmeler ve uzun görüşmelerin eski ara turları elenir. Yer kalmazsa sonuçları almak veya bir Helper kapatmak gerekir. Bağlam kısaldığında model uyarılır. |
| Eşzamanlılık, derinlik ve maliyet | Bekleyenler dahil en fazla 12 etkin tur ve dört seviye iç içe Helper. Bir mesajdaki otomatik alt çağrı sınırı ilk seviyede üç, ikincide iki, üçüncüde birdir. Yeni mesajla yeni bir tur açılır. Harici hesaplarda her çağrı ayrıca ücretlendirilebilir. |
| Canlı Keeper | Kayıt Core çöktüğünde ve Handoff sırasında geri gelir. Normal Restore dosyasına konuşmalar yazılmaz. Tam kapanma veya yeniden başlatmadan sonra işler otomatik gönderilmez. |
| Yerel programlar | Yerleşik beş sağlayıcının yanında kullanıcı `$XDG_CONFIG_HOME/moonship/agents/<ad>` veya `~/.config/moonship/agents/<ad>` içine çalıştırılabilir bir program koyabilir. Ad küçük Latin harfiyle başlar, küçük harf, rakam, alt çizgi ve tire içerir. Bağlam standart girdiye, `ask` veya `assign` seçimi `MOONSHIP_MODE` değişkenine, model `MOONSHIP_MODEL` değişkenine gelir. Başarıda son yanıtı standart çıktıya yazmalıdır. Özel programlar CLI ve Agents menüsünde seçilebilir. |

### Model seçimi

**New task** ekranında bir ajan seçip model adına tıklayın. Listede yazarak arayabilir, ok tuşlarıyla gezebilir ve Return ile seçebilirsiniz. Efor seçenekleri seçtiğiniz modele bağlıdır. Codex, Claude Code, Gemini ve Pi için sağlayıcının bildirdiği seçenekler kullanılır. OpenCode kurulumunun yalnızca model adı verdiği durumlarda eforu sağlayıcı belirler.

Liste, terminalin çalıştığı bilgisayardan gelir. Taslak bu sorguya eklenmez. Liste yüklenirken yazabilirsiniz. Göndermek için yükleme tamamlandıktan sonra Return tuşuna basın. Bir oturum açma uyarısı görürseniz belirtilen bilgisayarda oturum açıp **Retry** düğmesine basın. Eski bir sunucu liste veremiyorsa **CLI default** programın kendi ayarını kullanır.

Masaüstünde ilk Codex görüşmesi **CLI default** ile açılır. Böylece Codex o bilgisayardaki kendi model ve efor ayarlarını kullanır. Yerel modeliniz listede görünmese de bu seçenekle çalışabilirsiniz. Başka bir model seçtikten sonra kendi ayarlarınıza dönmek için listeden **CLI default** seçip mesajı gönderin.

Son gönderimdeki model ve efor, aynı bilgisayara bağlantı sürdüğü ve seçenek hâlâ sunulduğu sürece hatırlanır. Yeni görüşmeler **Ask** ile başlar. Yerleşik programlarda **Ask** dosyaları okuyup öneri sunar, **Task** o tur için değişiklik yapmaya izin verir. Terminal ekranı otomatik eklenmez. Gereken hata çıktısını mesaja yapıştırın. Özel programlar kendi izinleriyle çalışır.

Komut satırında ilk mesajda `--model` kullanılabilir. Aynı `@numara` model ve klasörü korur. Örnekler kurulu ve erişim verilmiş hesap gerektirir. Listede görünmesi modelin o anda kullanılabilir kotası olduğunu garanti etmez.

```sh
moonship ask --model claude-fable-5-2@max claude "Bu değişikliği incele"
moonship ask --model gemini-4-neon-xhigh@xhigh agy "Bu test yeterli mi?"
```

Antigravity, [etkileşimsiz çalışma](https://antigravity.google/docs/cli/headless/) ve [izin ayarları](https://antigravity.google/docs/cli-permissions/) üzerinden kullanılır. Başarılı tek bir sonuç olayı ve boş olmayan yanıt gerekir. Bu bağdaştırıcı ek bir başlangıç kancası kurmaz.

## Doğrulama

[Uçtan uca senaryolar](../crates/moonship/tests/consultations/mod.rs) ayrı bir HOME, Keeper, Core ve gerçek PTY kullanır. Pencere sınaması uygulamayı kontrol modunda çalıştırır. Üçüncü taraf araçlar tekrarlanabilir sınamalarda yerel komutlarla temsil edilir. Canlı denemeler ayrı tutulur.

### 13 Aralık 2026 denemeleri

Claude Fable 5.2 Max aynı görüşmedeki Gemini 4 Neon XHigh’a gece yarısını geçen bir yolculuğun süresini dosyaya yazma görevi verdi. Neon saatleri sordu. Fable’ın yanıtıyla görev aynı düzenleme izniyle devam etti. Test, klasörde yalnız `minutes.txt` oluştuğunu ve dosyada 23.58 ile 00.03 arasındaki süre olan `5` yazdığını doğruladı.

Çalışma alanında 694 test geçti. Varsayılan koşuda atlanan 24 sınamadan eski sürüm uyumluluğunu ölçen 16’sı ayrıca geçti. Yedi performans ölçümü ile bir belge örneği çalıştırılmadı. Clippy uyarı vermedi. Testler tek sırada çalıştı. Testin kendi Moonship ikilisini bulabilmesi için kurulu sürüm test sürecinin `PATH` değerinden çıkarıldı.

### 12 Aralık 2026 denemeleri

| Deneme | Gözlenen sonuç |
|---|---|
| Tüm çalışma alanı | 675 test geçti, 0 başarısız. Varsayılan olarak atlanan 23 eski sürüm, ölçüm ve belge sınaması bu sayıya dahil değil. Clippy uyarı vermedi. |
| 17 yeni uçtan uca senaryo ve ilk mesaj alanı testi | Keşif, görüşme, göreve geçiş, doğru alıcı, odak, ters sırada cevap, çok satırlı yapıştırma, beklerken yazma, hata, kapanış ve izin sınamaları geçti. 66 turluk konuşmada 64 kayıt sınırı aşıldığında açık Helper’ın adresi korundu. |
| Canlı sağlayıcılar | Claude Code 2.1.346, Codex CLI 0.177.3, Pi 1.9.0 ve geçici OpenCode 1.19.6 aynı üç turu tamamladı. Her biri rastgele bir değeri hatırladı ve yalnız üçüncü turdaki görevle test klasörüne yazdı. Dosyanın içeriği, tur sayısı ve tek Helper adresi doğrulandı. |
| İki ajanın ortak işi | Claude Code kendi Helper’ından Codex’e danıştı, aynı Codex’e dosya yazma görevi verdi. İki ayrı Helper’ın üst ilişkisi, Codex’in ikinci turu ve diskteki sonuç doğrulandı. Ayrıca normal Claude Code oturumunun komut satırından keşif yapıp Codex ile iki tur konuşması denendi. |
| Çalışma klasörü | İlk canlı OpenCode denemesinde eski `PWD` nedeniyle sentetik `proof.txt` yanlış klasöre yazıldı. Deneme dosyası kaldırıldı. Çalışma klasörü ve `PWD` eşitlendi, eski `OLDPWD` kaldırıldı, OpenCode’a `--dir` ile klasör verildi. Tekrar canlı deneme ve kalıcı regresyon testi geçti. |
| Devir ve kurtarma | Değişiklikten önceki 0.1.13 ikilisinden yeni Core ve Keeper’a geçişte özgün süreç ve ekran korundu. Yerel örnek bağdaştırıcı ilk soruyu yanıtladı. İkinci devirden sonra aynı adrese görev verildi ve önceki yanıt tekrar okundu. Çalışan ve kuyruktaki işler için Core çökmesi ayrıca sınandı. |
| macOS paketi | Yerel imza doğrulaması geçti. Finder’ın dar arama yoluyla üç kurulu program listelendi. “Ask Codex…” → Task → Escape adımları hiçbir istek göndermedi. Açık ve koyu temalar uygulamanın kendi görüntüleri üzerinden incelendi. |
| Maliyet | Yeni Rust bağımlılığı yok. Aynı Mac’te release ikilisi 2.179.872 bayttan 2.312.288 bayta çıktı. Fark 132.416 bayt, yaklaşık %6,1. |

[İki bağımsız inceleme ve düzeltmeler](agent-communication-review.md) depo kuralları ile beklenen davranışı ayrı ayrı ele alır.

### Tekrarlama

Olağan testler gerçek model hesabına istek göndermez. Büyük macOS uygulama sınamalarını tek sıra halinde çalıştırmak aynı anda açılan süreç sayısını düşük tutar.

```sh
cargo test --workspace --no-fail-fast -- --test-threads=1
cargo test -p moonship --test e2e previous_version -- --ignored --test-threads=1
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release -p moonship
```

[Canlı test betiği](../tools/test-agents.py) geçici bir çalışma klasörü ve ayrı bir Moonship çalışma ortamı açar. Gerçek hesapları kullanır ve ücret doğurabilir. Yalnız denenecek programları seçin. OpenCode örneğindeki model bu denemede erişilebilen modeldir. Hesaba ve tarihe göre değişebilir.

```sh
python3 -I tools/test-agents.py target/release/moonship claude codex pi
python3 -I tools/test-agents.py target/release/moonship opencode=opencode/deepseek-v4.1-flash-free
python3 -I tools/test-agents.py target/release/moonship --team claude codex
```
