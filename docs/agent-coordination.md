# Bir iş başka ajana geçtiğinde Moonship neyi takip etmeli?

**14 Aralık 2026** · [Başlangıç sürümü 0.10.0](https://github.com/burakgon/moonship/tree/b5200ad5991a883d8cfbdcc16b095b949adb674a) · [Ürün örnekleri ve kaynaklar](agent-coordination-evidence.md) · [Kod düzeyinde önceki karşılaştırma](agent-communication-sources.md) · [Mevcut danışma sistemi](agent-communication.md)

Bir kullanıcı “Android sürümünü ayrı sekmede geliştir, iPhone’daki hiçbir özelliği atlama” dediğinde sonraki soruları sormak zorunda kalmamalı.

- **Kim ne yapıyor?** İş, ekip, hedef bilgisayar, çalışma klasörü ve teslim ölçütleri birlikte bulunmalı.
- **Bana ihtiyaç var mı?** Bir ajan çalışırken soru sorabilir. Bir başkası cevap olmadan hiç ilerleyemeyebilir. İkisi de görünür kalmalı.
- **Ne değişti, neye güvenebilirim?** Yanıt, dosya değişikliği, test, inceleme, kurulum ve yayın ayrı ayrı doğrulanmalı.
- **Bir şey ters gittiğinde ne yapabilirim?** Yarım işi, etkisini ve güvenli devam yolunu göstermeli. Kullanıcının hangi pencereye ne yazdığını hatırlamasına dayanmamalı.

Bu belge bir ürün kapsamı ve kabul planı. “Bugün” bölümü başlangıç sürümüne ait. Aşağıdaki hedeflerin tümü o sürümde bulunmuyor. Kod testleri, ürün kılavuzları, hata bildirimleri ve tasarım önerileri ayrı tutuldu. Diğer ürünlerle hız veya kullanılabilirlik sıralaması yapmak için aynı görevlerle karşılaştırmalı kullanıcı testi gerekir.

## Yaşanan olay bize neleri gösteriyor?

1. İlk yardımcı koordinatörün kendi aracıyla başlatıldı. Moonship’te yeri ve bağlantısı yoktu. Kullanıcı “ayrı sekme” dediğinde katılım sözleşmesinin eksikliği ortaya çıktı.
2. Ayrı bir etkileşimli terminal açıldı. Normal sekme, Moonship üzerinden verilmiş bir görev gibi otomatik olarak sonuç adresi edinmiyor. Görünürlük sağlandı, takip sorumluluğu hâlâ kişinin belleğinde kaldı.
3. Terminal çalışırken Codex eşzamansız bir soru açtı. Bu sırada `agents --json` çalışıyor bilgisini verdi. `accepting` alanı bir Moonship yardımcısına yeni ileti yazılabileceğini söylüyor. Ajanın kullanıcıdan girdi bekleyip beklemediğini söylemiyor.
4. Kullanıcı uyardıktan sonra soru ilgili sekmede yanıtlandı. Soruya bakılması, soru aracının kabulü, yanıtın alınması ve yardımcının devam etmesi dört bağımsız olay. Her biri diğerinden önce veya sonra farklı bir cihazda gözlenebilir.
5. iOS ile eşdeğerlik gibi yüzlerce ayrıntı içeren bir hedef, kısa bir başlangıç mesajından doğrulanamaz. İşin kapsamı değiştikçe sorumlu, kanıt ve eksik kalemler de güncellenmeli.

Bu vakada hem görevlendirme yolu hem takip disiplini eksikti. Bir dış aracın Moonship’i çağırmadan başlattığı işi kendiliğinden bildiğimizi varsayamayız. Ajanın Moonship’i bulması, seçmesi, işi kaydetmesi ve teslimatı doğrulaması için açık bir yol gerek.

## Hangi örneği nerede kullanmalı?

| Ürün | Kaynakta görülen güçlü davranış | Moonship için karar |
|---|---|---|
| [T3 Code](https://t3.codes/docs/subagents) | T3’ün başlattığı ve sağlayıcının kendi açtığı yardımcılar farklı yeteneklere sahip. [Soru işleyicisi](https://github.com/pingdotgg/t3code/blob/75f8e9fa269a89a8d2ed5068cd566ce8351f1e72/apps/server/src/orchestration-v2/DelegatedTaskQuestionReactor.ts) devam eden iş ile bekleyen işi ayırıyor. | Her işi ağaca bağla. Yalnızca desteklenen eylemleri sun. İşi veren kişi veya ajan meşgulken de soruyu ve sonucu sakla. |
| [Orca](https://orca.dev/docs/cli/orchestration) | Bir defalık mesajı, görevi, denemeyi ve koordinatör kararını ayırıyor. [Agents](https://orca.dev/docs/activity) çalışma alanları arasında olaydan doğru panele götürüyor. | Sıradan danışmayı bir adımda tut. Bağımlılıklar ve deneme geçmişi gerekince ayrı ayrıntılar aç. Eski çalıştırma yeni işin sonucunu kapatamasın. |
| [Herdr Desktop](https://herdr.dev/guide/) | [Yardımcıyı başlatma ve geri bildirim](https://herdr.dev/) ajan tarafından yürütülebiliyor. [Masaüstü listesi](https://github.com/herdrdev/herdr-app/blob/3b155aa71d8945d8fc3c5fbeb2be9ac711ce7885/defaults/mods/agents/main.js) alt işin dikkat gereksinimini üstte gösterebiliyor. | Sekme isteğini karşıla, odağı koru ve görevin sahibini yerleşimden bağımsız tut. Kullanıcının yazdığı satıra arka planda metin veya Return ekleme. |
| [Claude Code Agent Teams](https://code.claude.com/docs/en/agent-teams) | Deneysel ortak görev listesi, bağımlılıklar ve ekip içinde doğrudan mesajlar. Belgelenmiş eşgüdüm, sürdürme ve maliyet sınırları var. | Bir alt görevi tek kişi üstlenebilsin. Farklı ajanlar birbiriyle konuşurken sorumluluk, maliyet ve dosya kapsamı korunsun. |
| [Codex](https://developers.openai.com/codex/subagents/) | Alt görev ve onay kaynağı ayırt edilebiliyor. [Eşzamansız soru çağrısı](https://github.com/openai/codex/blob/4c7187ed9a402e1fa20b8833552154d6c04d877c/codex-rs/core/src/tools/handlers/request_user_input_async.rs#L133-L145) soruyu gösterdikten hemen sonra dönebiliyor. | Gerçek soruya ve eşleşen yanıta bak. Kapsama girmeyen sürümde açıkça “durum bilinmiyor” de. Bir izin kararını başka ajan adına verme. |
| [GitHub Copilot](https://docs.github.com/en/copilot/how-tos/copilot-on-github/use-copilot-agents/manage-and-track-agents) | Çalışan işi yönlendirme, oturumu durdurma ve [çıktıyı inceleme](https://docs.github.com/en/copilot/how-tos/copilot-on-github/use-copilot-agents/review-copilot-output) farklı adımlar. | “Sırada”, “uygulandı”, “inceleme bekliyor” ve “kabul edildi” ayrı insan eylemleri doğursun. |
| [A2A görev yaşam döngüsü](https://a2a-protocol.org/latest/topics/life-of-a-task/) | Konuşma bağlamı, tekil iş ve teslim edilen çıktı ayrı kimlikler taşır. [Uzun süren işler](https://a2a-protocol.org/latest/topics/streaming-and-async/) farklı yollarla izlenebilir. | Sonucu düzeltme isteği için önceki sürümü koru. Kaçan bildirimden sonra kaynağa dönüp güncel durumu al. Protokolün tamamını kurmayı önkoşul yapma. |

### Tekrarlanan belirtiler

[T3’te ana işin boşta kalması](https://github.com/pingdotgg/t3code/issues/16900), [Orca’da iç içe klasördeki işin listede görünmemesi](https://github.com/stablyai/orca/issues/58171) ve [Codex’te bekleyen kullanıcı isteği sinyalleri](https://github.com/openai/codex/issues/62039) birer kullanıcı raporu. Bugünkü sürümlerde hatanın sürdüğünü kanıtlamazlar. Testte sırayla uyanmayan görev sahibini, görünür yerleşime bağlı yanlış filtreyi ve eksik sağlayıcı olayını taklit et.

## Bugün hangi parçalar var?

| 0.10.0 davranışı | Sağladığı güvence | Kalan açıklık |
|---|---|---|
| [Dizin](../crates/moonship/src/directory.rs), [başlangıç bilgisi](../crates/moonship/src/agents.rs) | Programın kurulumu ile çalışan görüşmeyi ayırıyor. | Harici araç işi görünür açmayı atlayabiliyor. Etkileşimli sekme ile kayıtlı görev eş anlamlı görünmemeli. |
| [Görev defteri](../crates/moonship/src/consult/mod.rs) ve [sahiplik](../crates/moonship/src/core/conversations.rs) | Bir tura bir makbuz, anahtar ile tekrar koruması, sıra, durdurma, soru ve kontrollü devam. | Sınırlandırılmış canlı geçmiş kalıcı proje geçmişini karşılamıyor. Kartta görülen kullanıcı soruları ile ajanın teslim almadığı sonuçlar farklı kümeler. |
| [Yardımcı programı](../crates/moonship/src/consult/provider.rs) ve [kart](../crates/moonship/src/consult/console.rs) | Bir alt yardımcının sorusunu gönderen ajana taşıyabiliyor. Önceki talimatın yetkisi sonraki tura geçmiyor. | Etkileşimli bir araç farklı bir arayüz kullanabilir. Alt işin sorusuyla normal metin yanıtı karıştırılmamalı. Özel programlar kendi işletim sistemi izinleriyle çalışıyor. |
| [Durum protokolü](../crates/vt/src/status.rs) ve [şerit](../crates/moonship/src/app/sidebar.rs) | Bildirilen ve tahmin edilen durum farklı. Görülmemiş uyarı öne çıkıyor. | Tek temsilci kayıt bütün açık soruları anlatamayabilir. Uyarıyı görmek işi çözmüyor. |
| [Telefon](../mobile/App/Agents.swift) ve [köprü](../crates/moonship/src/bridge/mux.rs) | Seçili terminalin konuşması, geçmişi, gelen kutusu ve yanıtı var. | Tek bağlantı veya açan terminal odağında kaybolmaya açık. Ağ kesintisi ile gerçek iptal ayrılmalı. |
| [Değişiklik inceleme](../crates/moonship/src/review.rs) ve [çalışma alanları](cross-platform.md) | Farklı dallarda iş başlatılabilir ve satıra yorum yapılabilir. | Bu klasördeki bütün farkları bir ajana atfetmek hatalı. Görevden sonuca, sonuçtan teste doğrulanmış bağ gerekir. |

## Hedef deneyim

**İş ver.** Kullanıcı “Kargo ücretini incele” yazar. Aynı klasörde açık bir görüşmeye dönme, danışma ve değişiklik isteme seçeneklerinin farkını kısa bir cümle anlatır. Yazma izni gerektiren seçenek eylemle birlikte görünür. “Ayrı sekmede” seçimi işi taşımadan görünümünü belirler. Ekip işlerinde başlatmadan önce tek ekranda kimin hangi dosyalara dokunacağı ve neyi teslim edeceği görülebilir.

**Takip et.** Birleşik kutunun üstünde “Sana sorulanlar”, sonra “İncelenecek sonuçlar”, altta “Çalışanlar” bulunur. Her satır bir sonraki eylemi, iş adını ve kaynağını gösterir. Sayı açık kararlara aittir. Uyarı, cevap ve bildirim sayıları toplanıp aynı iş üç kez gösterilmez. Tek görev, on yardımcı ve üç bilgisayarda aynı sıralama geçerli. Filtreler gizli kalan kritik işi açıklar. Bir ekrana dokunmak dışında başka eylem gerekmiyorsa fazladan onay penceresi açılmaz.

**Karar ver.** “Kargo sınırı tam 500 TL olan siparişleri de kapsıyor mu?” sorusu görevle birlikte görünür. “Diğer kontroller sürüyor” ile “Cevabın olmadan ilerleyemiyor” ayrılır. İzin, oturum açma ve maliyet artışı ayrı görünümdedir. Ajan cevabın zaten verildiğini biliyorsa bunu kaynakla birlikte önerebilir. Yalnız insanın verebileceği yetkiyi sahiplenemez. Sahibi olmayan, kaynağı doğrulanamayan ve süresi dolmuş istekte otomatik gönderim yapılmaz.

**Sonucu incele.** “İki dosya değişti. Sepet testi geçti. Ödeme testi çalışmadı.” Özetin her satırı ilgili farka, çalıştırmaya veya bilinmeyen duruma götürür. “Düzeltme iste” ilgili sürümü ve seçili satırı yeni taslağa koyar. Ajanın sonucu kabul etmek, birleştirmek, imzalamak ve yayımlamak ayrı yetkilerdir.

**Tekrar bağlan.** Telefon hücresel ağa geçerken taslak yerinde kalır. Kimlik ve sürüm doğrulanana kadar gönderim durur. Cevap bilgisayardan verilmişse kimin çözdüğü gösterilir. Eski taslak yeni soruya gönderilmez. Kısayol, dokunma ve ekran okuyucu aynı sonucu sağlar. Mobilde tam ekran ayrıntı, geniş ekranda aynı listenin yanında ayrıntı açılabilir.

## Birbirine karışmaması gereken kayıtlar

| Kayıt | Kimlik ve sorumlu | Kural |
|---|---|---|
| Proje ve çalışma alanı | Doğrulanmış makine, depo, çalışma klasörü, başlangıç revizyonu | Aynı klasör adı, IP adresi veya yerel terminal numarası başka makineyi seçtiremez. |
| İş ve alt iş | İş numarası, sahibi, üst işi, kabul koşulları ve bağımlılıkları | Yerleşim, yeniden adlandırma ve sekmeyi taşıma sahipliği değiştirmez. |
| Deneme | Tek çalıştırma, sağlayıcı oturumu, kapsam, model, bütçe, başlangıç ve bitiş | Yeniden deneme yeni kimlik alır. Önceki süreçten gelen geç cevap yalnız kendi geçmişine eklenir. |
| Konuşma ve mesaj | Kaynak, alıcı, tur, teslim anahtarı, isteğin özeti | Gönderen sonucu teslim alana kadar kaybolmaz. İçerik alıcının sistem talimatı yerine geçemez. |
| Soru veya karar | Kaynak isteği, madde, tür, bekleyen taraf, geçerli durum, son kullanma | Görmek, ertelemek, taslak yazmak ve yanıtlamak farklı olaylar. Aynı isteği yalnız bir çözüm kapatır. |
| Sonuç ve kanıt | Deneme, sürüm, dosya veya çıktı özeti, sınama kapsamı, kabul eden | Çıktının alındığını bildirmek kullanıcının işin doğruluğunu onayladığı anlamına gelmez. |
| İstemci görünümü | Pencere, filtre, odak, okunma bilgisi, cihaz ve taslak | Uygulama kapanınca işin sahibi değişmez. Bir ekrandaki okuma diğer cihazdaki açık kararı düşürmez. |

### Durum tek kelimeye sığmıyor

- **Çalışma** sırada, başladı, çalışıyor, bekliyor, durduruluyor, bitti, başarısız, iptal veya doğrulanamıyor.
- **Karar** açık soru sayısı, kimin cevabının gerektiği, engelleyip engellemediği, izin veya kimlik gereksinimi.
- **Teslim** hazırlanıyor, kabul edildi, kaynağına ulaştı, işlendi, reddedildi veya sonuç belirsiz. Sağlayıcının kanıtlamadığı bir adım gösterilmez.
- **İnceleme** çıktı yok, kontrol bekliyor, kısmen doğrulandı, kabul edildi veya düzeltme istendi.
- **Bağlantı** canlı, kesik veya son durum doğrulanıyor. Son gözlemin kaynağı ve zamanı gösterilir. Bağlantı kaybı işi başarısız saymaz.

Örnek gösterim **Android · çalışıyor · sana 2 soru · Linux**. Bir soruyu açınca diğerinin sayacı kalır. Alttaki çalışma durumu değişmeden bir soru kapanabilir.


## 10 başlıkta 87 kabul senaryosu

**P0** iş, yanıt veya yetki kaybı riski taşır. İlgili özelliği yayımlarken bu senaryoyu engel say. **P1** takip edilebilirliği, kurtarmayı ve kullanım rahatlığını ölçer. **P2** temel akış doğru çalıştıktan sonra değerlendirilecek seçeneklerdir. Her satır önerilen bir sınamadır. Bir tasarımın veya testin tamamlandığını göstermez.

### A · Kim başlattı ve nerede?

| Kimlik | Öncelik | Risk | Nasıl sınanır? |
|---|---|---|---|
| A01 | P0 | İş görünmeden başladı | Kullanıcı başka bir ajana iş vermeyi ister. Görünür kayıt ve doğru sekme oluştur. Araç Moonship’e bağlı çalışamıyorsa bunu açıkça söyle, takip varmış izlenimi verme. |
| A02 | P0 | Yanlış alıcı | Aynı adlı iki ajanı iki makinede aç. Öndeki pencereyi değiştir. Teslimin makine, proje, görev ve ajanı değişmesin. |
| A03 | P0 | Gizli görev | Alt dalı katla, ayır, başka sekmeye taşı ve yeniden adlandır. Soru hâlâ listede bulunsun, gerçek alıcıya gitsin. |
| A04 | P0 | Kurulu sanılan program | Yalnız ayar dosyası olan ajan, oturum açmamış sağlayıcı ve çalıştırılabilir program farklı görülsün. Başlayamayan iş sessizce başka modele yönelmesin. |
| A05 | P1 | Yetenek farkı | Salt izlenebilen sağlayıcı alt işinde yazma, durdurma ve yanıt alanı gösterme. Hangi ana konuşmaya gidileceğini söyle. |
| A06 | P1 | Çifte sahiplik | Aynı makineyi Wi-Fi, Direct ve SSH üzerinden gör. Bağlantı değişince iş sayısı artmasın, kimlik doğrulanmadıysa farklı kaynakları birleştirme. |
| A07 | P0 | Başlatma yarıda kaldı | Sekme oluşunca sağlayıcıyı kapat. Çalışma kaydından tekrar deneme veya bağlantı düzelince devam seçilebilsin. Aynı teslim iki kez açılmasın. |
| A08 | P1 | İlk kez kullanım | Yeni kullanıcı komut veya terminal numarası bilmeden danışsın, ayrı sekmede iş versin ve yanıtı bulsun. Her eylemden önce alıcı görünsün. |

### B · İşin sınırı ve paylaştırılması

| Kimlik | Öncelik | Risk | Nasıl sınanır? |
|---|---|---|---|
| B01 | P0 | Eksik kapsam | iOS sürümünü Android’e taşıma isteğini özellik, durum, kabul koşulu, sorumlu ve kanıtlara bağla. Bir özellik kaynaktan çıkıp eklenince eksik satırı yakala. |
| B02 | P0 | Yetki belirsizliği | Danışma ile düzenleme arasındaki seçimi kullanıcı açıkça yapsın. Alıntı, dosya içeriği, terminal çıktısı, bir yanıt ve alt iş izin veremesin. |
| B03 | P0 | Aşan alt görev | Salt okuma yetkisiyle açılan iş düzenleme yapan yardımcı başlatmayı denesin. Başka klasöre, makineye, hesaba veya ağa da kapsam genişleyemesin. |
| B04 | P0 | Bağlam kaybı | Uzun konuşmayı kısalt. Hedef, izin, dosya sınırı, yapılmaması gerekenler ve teslim ölçütleri ulaşsın. Eksik geçmişi görünür kıl. |
| B05 | P1 | Yanlış revizyon | Bir ajan eski dalı incelerken ana dalı değiştir. Hangi revizyonda konuşulduğu anlaşılsın. Yeni dosyaya eski talimat sessizce uygulanmasın. |
| B06 | P1 | Bağımlılık döngüsü | A ve B birbirini beklemeyi denesin. Döngü gösterilsin, yeni bağ reddedilsin. Beklemeyen C ilerleyebilsin. |
| B07 | P0 | Aynı iş iki kez üstlenildi | İki ajan aynı boş işi aynı anda istesin. Birine ver, diğerine yeni sahibi ve durumu göster. |
| B08 | P1 | Kısmi devir | Görev başka ajana geçerken eski ajan mesaj göndersin. Yeni sahibi, kalan işler, yetkiler, kararlar ve geçmiş korunsun. Eski girişin işlem yetkisi bitsin. |

### C · Sorular, izinler ve sorumluluk

| Kimlik | Öncelik | Risk | Nasıl sınanır? |
|---|---|---|---|
| C01 | P0 | Çalışırken soru | Ajan ilerlerken üç soru açsın. Hem çalıştığı hem karar beklediği görülsün. İkinciyi yanıtla, iki soru açık kalsın. |
| C02 | P0 | Sessiz tıkanma | Ajan yanıt olmadan devam edemesin. Gecikme ve gerçek engel ayrı görünsün. Yanıtı verebilecek kişiye veya ajana tek çağrı gitsin. |
| C03 | P0 | Görüldü sanılan çözüm | Soruyu aç, ertele, sekmeyi değiştir ve bilgisayarı uyut. Uyarı okunmuş olsa da açık karar durmaya devam etsin. |
| C04 | P0 | Soruya benzeyen metin | Normal cevaba soru işareti, sahte işaretler, renk kodları ve komut ekle. Yapılandırılmış kaynak yoksa soru, yetki veya işlem doğmasın. |
| C05 | P0 | Kabul edildi sanılan yanıt | Sağlayıcı soruyu aldığını bildirsin. Asıl karar gelene, açıkça geri çekilene veya o istek sona erene kadar kapatma. |
| C06 | P0 | İzin ile soru karıştı | Sıradan soru, dosya izni, giriş isteği ve insan onayı aynı anda doğsun. Sıradan metin hiçbiri için örtülü izin üretmesin. |
| C07 | P0 | İki cihaz cevapladı | Telefon ve masaüstünden aynı isteğe farklı cevap ver. Tek geçerli cevap olsun. Diğerindeki metin taslak kalsın ve kimin çözdüğü açıklansın. |
| C08 | P0 | Eski soru geri geldi | Bir soru kapanınca aynı ajan aynı metni tekrar sorsun. İlk bildirime verilen yanıt ikinci isteğe gitmesin. |
| C09 | P0 | Yanıt sahibine ulaşmadı | İşi veren ajan meşgul, taşınmış, kapanmış ve bağlantısı kesik durumlarda ayrı ayrı dene. Kullanıcı alıcıyı görsün, yetkili olmadıkça yeni birine aktarılmasın. |
| C10 | P1 | Boşta kalan kişi | Yanıt için zaman sınırı ver. Ertele, geri çek ve süresini aş. İlkeleri önceden tanımlı olmayan kararı kendiliğinden onaylama. |
| C11 | P1 | Gereksiz yönlendirme | Cevap görev tarifinde açıkça varsa sorumlu ajan kaynakla cevaplayabilsin. Kişisel tercih, gizli bilgi ve yetki gerektiğinde insana gelsin. |

### D · Mesaj ve teslimat

| Kimlik | Öncelik | Risk | Nasıl sınanır? |
|---|---|---|---|
| D01 | P0 | Kaynak karıştı | Aynı isimli iki yardımcının sonucunu ters sırada döndür. Her cevap açan ajan, görev, deneme ve konuya ayrı bağlansın. |
| D02 | P0 | Mesaj iki kez gitti | Kayıt sonrası cevabı düşür. Aynı anahtarla geri dönünce aynı makbuzu ver, içerik değiştiyse reddet. Kayıt kaybolmuşsa belirsizliği açıkla. |
| D03 | P0 | Yazılan satır bozuldu | Kullanıcı komut yazarken veya soru taslağı açıkken yardımcı bitirsin. Giriş içeriği, imleç, pano ve odak aynen kalsın. Kabukta hiçbir şey çalışmasın. |
| D04 | P0 | Sonuç okunmadan kayboldu | Üç sonuç getir. Geçmişe bak ve ikincisini teslim al. Yalnız ikinci teslim kapansın, açık sorular etkilenmesin. |
| D05 | P0 | Bekleme bitti | Komutun bekleme süresi dolsun. Sağlayıcı çalışmaya devam etsin. Kullanıcı aynı makbuzla sonucu alsın, otomatik ikinci ücret oluşmasın. |
| D06 | P1 | Yanıtın anlamı belirsiz | Mesajın kabulü, karşı tarafta görünmesi, uygulanması ve sonucun dönüşü ayrı gösterilsin. Doğrulanamayan aşamayı başarılı gösterme. |
| D07 | P1 | Sıralama ve araya girme | Sıraya üç düzenleme koy. İlkinde açıklama istenince devam yanıtını öne al, diğerlerini bilinçli devam kararına kadar duraklat. |
| D08 | P0 | Hatalı otomatik uyanma | Merkez ajan meşgulken iki yardımcı bitirsin. Gerçek kanaldan bildirim gitsin. Başka bir terminali veya kapanan oturumu kendiliğinden çalıştırma. |
| D09 | P1 | Çok uzun ve farklı dilde metin | Çok satırlı Türkçe, emoji, sağdan sola yazı, uzun kod ve büyük dosya ekle. Sınırı belirt, sessizce kırpma, içeriği günlük veya komut satırına sızdırma. |

### E · Arıza ve kurtarma

| Kimlik | Öncelik | Risk | Nasıl sınanır? |
|---|---|---|---|
| E01 | P0 | Ağ geçişi | Canlı akış sırasında Wi-Fi’dan mobil veriye geç. Aynı kaynaktan durum al, eksik kayıtları geri getir, yinelenenleri ayıkla. Kullanıcı onayını yeniden gönderme. |
| E02 | P0 | Kısmi bağlantı | Üç sunucudan biri kaybolsun. Diğer iki kutu kullanılabilsin. Kayıp olan “boş” görünmesin. Son kesin güncelleme ve kurtarma yolu gösterilsin. |
| E03 | P0 | Canlı güncelleme | Ana süreç yeniden başlarken bir çalışma, bir soru, bir sonuç ve bir sıra açık olsun. Sürüm devrinden sonra doğru tur ve sahiplik geri gelsin. |
| E04 | P0 | Tam kapanma | Bilgisayarı yeniden başlat. Önce hangi süreçlerin gerçekten sürdüğünü doğrula. Kalıcı kayıt yoksa eski işi yeniden çalıştırmadan durumu açıkla. |
| E05 | P0 | İşlem veya cihaz kimliği değişti | Makineyi yeniden kur, işlem numarasını yeniden kullan, aynı ada başka sekme aç. Önceki soruya ait veri veya işlem yeni kaynağa aktarılmasın. |
| E06 | P0 | Kayıp ve sırasız olaylar | Bir kaydı atla, geç bir olayı tekrar gönder ve saati geri al. Son durum geriye gitmesin. Tutarsızlıkta yetkili kaynaktan güncel görünümü iste. |
| E07 | P0 | Sağlayıcı sınırına ulaştı | Ücret sınırı, kimlik hatası, zaman aşımı, disk dolması ve geçersiz yanıtı ayrı göster. Hangi adımların yapıldığı bilinmeden otomatik yeniden çalıştırma. |
| E08 | P1 | Eski sürüm | Eski sunucuda yeni özellik kullan. Desteklenen işlemler çalışsın, eksik yetenek ve hangi tarafta güncelleme gerektiği görünsün. Güvenlik koşulunu kaldırma. |
| E09 | P1 | Takılmış görünen iş | Bir araç uzun sürsün ve çıktı vermesin. Son hareketi göster, sırf sessizlik yüzünden öldürme. Kontrol et, durdur ve yeniden dene seçenekleri bağlama uygun olsun. |

### F · Çakışma, iptal ve maliyet

| Kimlik | Öncelik | Risk | Nasıl sınanır? |
|---|---|---|---|
| F01 | P0 | Çakışan değişiklik | İki ajan aynı çalışma alanında örtüşen dosyalara yazmayı planlasın. Bağımsız dal, farklı dosya veya sıraya alma sun. Son yazan önceki işi ezmesin. |
| F02 | P0 | İptal ile sonuç yarışı | İptalin hemen öncesinde ve sonrasında sonuç teslim et. Kesin bir son durum oluşsun, önceki değişiklikler ve geç sonuçlar açıklansın. |
| F03 | P0 | Alt dal durduruldu | İş hiyerarşisinde bir alt dalı durdur. Kardeşler, bağımsız sekmeler ve kişisel işler etkilenmesin. Sıradaki yazma işi kendiliğinden başlamasın. |
| F04 | P0 | Ana görev kapandı | Önizlemeyi kapatma, terminali sonlandırma ve tüm dalı durdurma sonuçlarını açıkla. Yetim kalan işi güvenli şekilde teslim almaya veya kapatmaya izin ver. |
| F05 | P0 | Denetimsiz çoğalma | Sonsuz yönlendirme, birbirine cevap döngüsü ve aşırı alt iş dene. Eşzamanlılık, derinlik, kredi, süre ve yetki sınırlarını koru. |
| F06 | P1 | Maliyet görünmüyor | Model değiştir, ikinci deneme başlat, olası toplam tüketimi anlat. Rakam sağlayıcıdan gelmiyorsa “bilinmiyor” de. |
| F07 | P1 | Kuyruk düzenleme | Bekleyen mesajı düzenle, sil, geri al. Sıranın hangi sürümünde ne olacağı ve hangi düzenleme izniyle çalışacağı açık olsun. |
| F08 | P1 | Geri alma | İşi durdurduktan sonra yalnız doğrulanmış kendi değişikliğini geri almayı teklif et. Başka kişinin sonradan değiştirdiği satırlara, çalıştırılan hizmetlere ve yayınlara dokunma. |

### G · Gizlilik ve denetlenebilirlik

| Kimlik | Öncelik | Risk | Nasıl sınanır? |
|---|---|---|---|
| G01 | P0 | Sahte gönderici | Bir süreç komşu terminalin numarasını, başlığını veya tahmin edilebilir anahtarı kullansın. İzin verilmeyen sonucu alamamalı ve başkası adına rapor yazamamalı. |
| G02 | P0 | Girdi kötüye kullanımı | Yardımcı yanıtında sistem talimatına benzer metin, kontrol dizisi, hassas dosya yolu ve izin yükseltme isteği olsun. İçerik veri olarak gösterilsin. |
| G03 | P0 | Özel veri | Kilit ekranda, bildirimde, kopyalanan tanıda, ekran paylaşımında ve günlüklerde istem, cevap, gizli yol, anahtar veya komut yer almasın. Açık paylaşım öncesi önizleme sun. |
| G04 | P0 | İzin geri çekildi | Bir cihazın erişimini görev sürerken kaldır. Yeni veri ve eylem ulaşmasın. Makinede izinli sürecin devam edip etmediğini sahibine göster. |
| G05 | P0 | Yetkisiz cevap | Kimlik doğrulama, ücretli işlem, ağ izni ve dışarı yayın için doğru insana yönlendir. Yardımcının kendi cevabı veya önceki görevden kalan onay geçersiz olsun. |
| G06 | P1 | Veriyi kaldırma | Geçmiş boyutu ve saklama ömrünü açıkla. Silme, arşivleme, bağlantı kaldırma ve makinedeki sağlayıcı günlüğünün etkileri ayrı görünsün. |
| G07 | P1 | İz sürme | Kullanıcı “Bunu kim neden yaptı?” dediğinde işi, izni, denemeyi, teslimi ve incelemeyi birbirine bağla. Teşhis verilerinde içeriği varsayılan olarak dışarıda tut. |

### H · Sonucu doğrulama ve teslim

| Kimlik | Öncelik | Risk | Nasıl sınanır? |
|---|---|---|---|
| H01 | P0 | Yanlış başarı | Ajan başarı bildirsin ama test kırmızı, boş veya yarıda kalsın. Bildirim ile doğrulamayı ayrı göster. İnceleme başarıyla hata bulabilir. |
| H02 | P0 | Yanlış sürüm | Bir dosyayı inceleme ile kabul arasında değiştir. Eski test veya eski önizleme yeni sürümü onaylamasın. Etkilenen kanıtları yenile. |
| H03 | P0 | Eksik platform | Masaüstünde geçti, mobilde denenmedi. Desteklenen cihaz ve sürüm matrisinin eksikleri görünür kalsın. “Tümü geçti” yazmasın. |
| H04 | P1 | Sonucu geri gönder | Üç değişiklikten ikisini seçip aynı ajana düzeltme iste. Seçim ve bağlam taslakta doğrulansın, gönderim yeni denemeye veya tura bağlansın. |
| H05 | P0 | Yanlış ilişkilendirme | Aynı klasörde kullanıcı da çalışsın. Otomatik olarak tüm farkı ajana bağlama. Doğrulanabilen, ortak ve bilinmeyen değişiklikleri ayır. |
| H06 | P0 | Yayın birleştirmeyle karıştı | İnceleme kapatılınca dal birleşmesin. Birleştirilen sürüm, imzalanan paket ve cihaza yüklenen sürüm ayrı doğrulansın. |
| H07 | P1 | Sonradan gelen kullanıcı hatası | Yeni raporu ilgili iş ve sürüme bağla. Önceki kabulün artık hangi koşulu karşılamadığını göster. Aynı sorunu benzer akışlarda da tekrarla. |

### I · Kullanım kolaylığı ve ölçek

| Kimlik | Öncelik | Risk | Nasıl sınanır? |
|---|---|---|---|
| I01 | P0 | Açık karar kayboldu | Dar pencere, katlı telefon, yatay yön, büyük yazı, klavye ve katlanmış dalda en önemli eylem erişilebilir kalsın. Açılıp kapanan menü veya kayıp taslak olmasın. |
| I02 | P1 | Bildirim yorgunluğu | Aynı işten yüz olay gönder. Özetle, önemli durumu sessizde de kutuda tut. Birden fazla cihazın aynı olay için ayrı ayrı ses çıkarmasını önle. |
| I03 | P1 | Erişilebilirlik | Klavye ve ekran okuyucuyla soruya git, kaynağını dinle, cevapla ve geri dön. Renk ve animasyon olmadan anlam korunsun. Hareket azaltma tercihini izle. |
| I04 | P1 | Yoğun iş yükü | Çok sayıda canlı terminal ve sonuç getir. Girdi, kaydırma ve çizim sürerken kutu donmasın. Uzun yanıtı yalnız gerektiğinde yükle. |
| I05 | P1 | Yanlış filtre | Aramada eşleşme yok, kaynak kapalı, liste boş, sistemin erişimi yok ve cevap gerekiyor durumları ayırt edilsin. Tümüne dönmek tek eylem olsun. |
| I06 | P1 | Sıçrayan liste | Okurken yeni bir olay gelsin. Seçili satır ve kaydırma korunsun, yazarken sıralama odak değiştirmesin. Başlıktaki sayaç doğru güncellensin. |
| I07 | P2 | Farklı alışkanlıklar | Yeni başlayan tek düğmeyle, uzman arama, kısayol ve komutla aynı görevi tamamlasın. Son kullanılan tercih izin yükseltmesin. |
| I08 | P2 | Paylaşılabilir çıktı | Bir işi meslektaşa gösterirken elle temizlenmiş özet ve seçili kanıtlar paylaşılabilsin. Gizli alanlar önizlenmeden dışarı çıkmasın. |


### J · Ajan Moonship’i nasıl tanıyıp kullanıyor?

| Kimlik | Öncelik | Risk | Nasıl sınanır? |
|---|---|---|---|
| J01 | P0 | Ajan nerede olduğunu bilmiyor | Yeni bir ajan aç. Bağlı bilgisayarı ve kendi terminalini odakla karıştırmadan bulsun. Terminalden bağımsız çalışan araç açıkça dışarıda görünsün. |
| J02 | P0 | Yüklü görünse de çalışmayan araç | Yalnız ayar klasörü olan, komutu silinen, oturum açması gereken ve hiç kurulmamış dört sağlayıcıyla sorgula. Keşif, giriş yapmasın ve hiçbir sağlayıcıyı başlatmasın. |
| J03 | P0 | Kendi sınırını bilmeyen yardımcı | Görüş istenen yardımcıya bir dosya yazma işi öner. Yetki bilgisi görevlendirmeye izin vermesin. İstek doğrudan iletilirse de reddedilsin. |
| J04 | P0 | Yeni istemci, eski bilgisayar | Bağlı bilgisayar yeni özelliği tanımıyor. Uyumlu keşif çalışsın, yeni işlem görünür bir gerekçeyle kapansın. Yerel bilgisayarda iş başlamasın. |
| J05 | P1 | Komutu ezberleme gereği | Ajan yalnızca bir hedef bildirsin. İlgili bölümün kısa açıklaması, gerçek bir örneği, ön koşulu ve doğrulama yolu kullanıcıya komut aratmadan bulunsun. |
| J06 | P0 | Kapsamı yanlış anlaşılan yanıt | Bir görev sorusu, etkileşimli terminal sorusu ve güvenlik onayı aynı anda gelsin. Her biri kendi kanalında kalsın. İzin veya özel bilgi istenince kullanıcı karar versin. |
| J07 | P0 | Ortamdan metin sızması | Sayfaya, isteme, proje adına ve terminal çıktısına ayırt edilebilir özel metin koy. Keşif ve soru bildirimi metni ya da yanıtı içermesin. Araç açıklaması değişmesin. |
| J08 | P1 | Yeni sağlayıcı ekleme maliyeti | Yeni bir ajan yaz. Uygulamayı yeniden derlemeden komutları keşfetsin, çalışmayı bildirsin, iki soruyu ayrı ayrı kapatsın, yardımcı ile haberleşsin. |
| J09 | P0 | Sahipliği belirsiz araç çağrısı | Araç sunucusunu terminal içinde, dışarıda ve uydurma terminal numarasıyla başlat. Bağlam taşımayan süreçler başka ajanların görevlerini, sekmelerini ve soru içeriklerini alamamalı. |
| J10 | P1 | Kullanıcı kurulumu geri alamıyor | Bağlantı önizlemesini göster, kurulumu iki kez yap, kaldır. Eski ayarlar, el ile eklenen talimatlar ve diğer sağlayıcıların kancaları korunsun. |
| J11 | P1 | Çok fazla araç arasından yanlış seçim | Metinle, komutla ve standart araç çağrısıyla aynı tarayıcı örneğini tamamla. Hedef bilgisayar, sayfa ve sonraki adım anlaşılır kalsın. |
| J12 | P0 | İzin kapsamının sessizce değişmesi | Bir araç yanıt verdikten sonra ana görev değişsin. Bir sonraki adımda kapsam yeniden doğrulansın. Başka bir görevin yetkisiyle yazma, yanıt verme veya işlemi tekrar başlatma mümkün olmasın. |

### J09 ve J12 için proje incelemesi

Moonship 0.13 ile **Git değişikliklerini paylaş** seçimi, tarayıcı ve soru bildirimlerinden bağımsız olarak yeni ajan sekmesinde yapılır. Özel istemcilerde **Diğer** bölümündeki komut bu seçime göre değişir. İstemci komutu kaydederse sonraki başlatmalarda da aynı seçenekleri kullanır. Bu seçim MCP listesini belirler. Ajanın kendi kabuk erişimi ve ayarları ayrı kalır.

| Sınama | Beklenen sonuç |
|---|---|
| Proje klasöründe ilgisiz bir süreç terminal numarasını taklit eder. | Dış süreç özel araçları göremez. Kullanıcının seçtiği başka bir sekmeye yönlendirme yapılmaz. |
| Sekme aynı adla farklı bir depo açar veya yardımcı yeni bir iş alır. | Açık kalan istemci yeni depoya ya da göreve geçemez. Önceki isteğin cevabı yeni göreve teslim edilmez. |
| Aynı dosya hem çalışma dizininde hem Git dizininde değişmiştir. | Her fark kendi anahtarıyla okunur. Geçmiş sürümün anahtarı güncel dosyayı açmaz. |
| Kullanıcı sayfalar arasında değişiklik yapar. | Geçersiz sayfa reddedilir. Birbirinden farklı iki sürüm tek yama olarak birleştirilmez. |
| Sadece Git seçiliyken eski bilgisayara bağlanılır. | Güncelleme gereksinimi görünür. Seçim değişmez, başka kipte kendiliğinden yeniden gönderim olmaz. |

[İstemci kılavuzu](agent-tools.md#git-review) · [Klasör ve görev denetimi](../crates/moonship/src/core/conversations.rs) · [Gerçek sekme sınamaları](../crates/moonship/tests/consultations/mcp.rs) · [Sayfalama ve Git sınamaları](../crates/moonship/src/review/tools/tests.rs)

## Uygulama ve yayın sırası

| Sıra | Kullanıcının elde ettiği sonuç | Bağımlılık ve ölçü |
|---|---|---|
| 1 · Görünür görev | Bir işe yeni sekmede başla. Açanla görev bağı kalsın. İşi veren kişi veya ajan tüm bekleyenleri ve geç gelen sonuçları kaybetmeden bulsun. | Mevcut makbuz ve sahiplik doğrulaması. A01–A08, C01–C09, D01–D05 ve I01. |
| 2 · Güvenilir karar | Çalışırken gelen soruyu fark et. Görüp ertelediğin soruyu daha sonra bul. Yanıtlarken yetkiyi koru. | Sağlayıcının desteklediği olaylar, güvenilir kaynak, eski sürümde açık sınır. C01–C11, D08, E01–E06 ve G01–G05. |
| 3 · İş ve teslim | Birden çok işte sahip, bağımlılık ve kanıtları gör. Çatışmayı ayır, doğrulanmamış teslimi aynı işe geri gönder. | Ayrı iş ve deneme kaydı, gönüllü kalıcı geçmiş, Git sürümüne bağlı kanıt. B01–B08, F01–F08 ve H01–H07. |
| 4 · Ekip ve makineler | Uzak bilgisayarlar arasında yetkili devir, durdurma ve tekrar deneme yap. Canlı takip ve maliyet denetimi sağla. | Kaynak kimliği, yeniden eşitleme ve veri politikası. D06–D09, E01–E09, G01–G07 ve I02–I08. |

Bu sıra geliştirme parçalarını anlatır. Güvenlik, erişilebilirlik ve platform kontrolleri her parçada uygulanır. Bir aşamanın tamamlanması sonraki aşamadaki işlerin de desteklendiği anlamına gelmez.

### Kayıt kaybında karar

- İşi açan terminal kaybolduğunda sonuç kayıtlı kaldığı sürece kullanıcıya gösterilir. İlgisiz ajana devretmek için yeni bir sahip ve kapsam gerekir.
- Son gönderim doğrulanamıyorsa “Teslimi doğrulayamadık” gösterilir. Yalnız teslimi sorgulamak güvenliyse bunu otomatik yap. Aynı metni yeniden yürütmek için kullanıcıdan yeni bir eylem bekle.
- Henüz sadece tek yönlü terminal bulunan programları “terminalde aç” ile göster. Yapılandırılmış desteği olmayan soruyu okundu veya yanıtlandı diye işaretleme.
- Sağlayıcı bir soru yerine yalnız durum sinyali veriyorsa özgün programa git. Kayıt biçimi, erişim veya eşleşme belirsizse içerik okuma veya otomatik tuş gönderimi yapma.

## Doğrulama planı

Her denemede örnek depo, iki eş adlı ajan, iki makine ve sentetik kullanıcı içeriği kullan. Aynı görevin hem dar hem geniş görünümünü sınarken gerçek kullanıcının ekranını veya iletilerini kaydetme.

| Katman | Nasıl sınanır? | Başarı işareti |
|---|---|---|
| Veri | Aynı olayın tekrarı, gecikmesi, iptal, kısmi kayıt, bozuk veri, kimlik ve sürüm değişimi. | Geçersiz karar yok. Sırası değişen olaylar aynı nihai sahip ve teslimi verir. |
| Komut ve süreç | Gerçek Core, Keeper ve yalıtılmış örnek sağlayıcı. Çalışan, cevap bekleyen, çöken ve geri gelen süreçler. | Tek çalıştırma, tek makbuz, doğru alıcı ve kayıpsız taslak. |
| Masaüstü | macOS ve Linux. Klavye, fare, dar pencere, yüksek ölçek, açık ve koyu tema, birden fazla pencere. | Kararı bulmak için ikinci uygulamaya veya komut satırına gerek yok. Arka plandaki sonuç odağı taşımaz. |
| Mobil | Katlı ve açık telefon, sıradan küçük telefon, büyük ekran, klavye, büyük metin, yatay yön, cihaz kilidi ve geri dönüş. | En önemli işlem ulaşılır. Aynı soruya iki yoldan cevap verilince tek çözüm oluşur. |
| Ağ ve sürüm | Yerel, Direct ve SSH bağlantısı. Eski istemci ile yeni sunucu. Yeni istemci ile eski sunucu. Yük, kesinti ve tekrarlı çerçeveler. | Süreç durumu ile bağlantı durumu ayrı. Çevrimdışı düğüm öteki işlere engel olmaz. |
| Gerçek sağlayıcı | Sabit sürümü ve etkin yetenekleri kaydet. Aynı soruyu eşzamanlı ve eşzamansız dene. Desteklenmeyen özelliği raporla. | Yapay sağlayıcının geçtiği test ile gerçek üretici desteği karıştırılmaz. |
| Kullanıcı deneyimi | Yeni kullanıcı ve deneyimli geliştiriciyle aynı deneme. Kararı bul, sorumluya ilet, değişikliği denetle, yanlış anlaşılmayı düzelt. | Yardımsız tamamlanma, yanlış hedef, süre, geri dönüş, fark edilmeyen karar, gereksiz uyarı ve fazladan iş ölçülür. |

**Önerilen hedefler.** Bütün denemelerde yanlış alıcı, çift yürütme, kayıp doğrulanmış karar ve izinsiz yetki artışı sıfır olmalı. Açık bir sorudan kaynağa en çok iki seçimle ulaşılsın. Yerel geçerli olayın kutuda görünmesi için yüzde 95 hedefi bir saniye. Uzak bağlantıda ek gecikmeyi ayrı ölç. Uzun iş sırasında girdi gecikmesini karşılaştır. Bunlar ürün hedefleridir, elde edilmiş ölçümler olarak okunmamalı.

**Başlangıç ölçümü.** 0.10.0 çalışma ağacında macOS üzerinde [38 iletişim testi ve ayrıca iki eski sürümden devir](../crates/moonship/tests/consultations/mod.rs) ile [bir değişiklik inceleme testi](../crates/moonship/tests/e2e.rs) geçti. Bunlar 75 senaryonun tamamını veya gerçek bir sağlayıcıdaki eşzamansız soruyu kapsamıyor.

```sh
cargo test --locked -p moonship --test e2e consultations -- --test-threads=1
cargo test --locked -p moonship --test e2e -- --ignored consultations::a_previous_version --test-threads=1
cargo test --locked -p moonship --test e2e review_changes_stages_only_the_preview_and_never_sends_a_draft -- --test-threads=1
```

**Yeni hata geldiğinde** önce kapsadığı durum geçişini ve değişmeyecek kuralı adlandır. Aynı işlemi farklı bir sağlayıcı, başka bir cihaz ve kesik bağlantıyla tekrarla. Kök nedeni düzelt, önceden başarısız olan testi ve benzer yolları yeniden çalıştır. Kanıtı sürüm ve platformla birlikte kaydet. Yeni bir sınıf ortaya çıkarsa bu tabloyu genişlet.
