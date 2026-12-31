# iPhone ve iPad’de Moonship

Bilgisayarlarınızdaki bütün ajanları görün, bekleyeni yanıtlayın, neyi
değiştirdiğini okuyun, gönderin ve sıradaki işi başlatın. Uygulama Türkçe
ve İngilizce kullanılabilir.

[English guide](README.md)

<p>
<picture><source media="(prefers-color-scheme: dark)" srcset="Pictures/list-dark.png"><img src="Pictures/list-light.png" width="250" alt="Liste: son yazdığınız zamana göre projeler; her projede bilgisayarının adı, her konuşmada ajanının işareti"></picture>
<picture><source media="(prefers-color-scheme: dark)" srcset="Pictures/workspace-dark.png"><img src="Pictures/workspace-light.png" width="250" alt="Sekmeleri, Terminal’i ve tuş çubuğuyla bir çalışma alanı"></picture>
<picture><source media="(prefers-color-scheme: dark)" srcset="Pictures/changes-dark.png"><img src="Pictures/changes-light.png" width="250" alt="Sıradaki adımı söyleyen düğmeyle Değişiklikler"></picture>
</p>

## Bilgisayar bağlama

Ajanlarınızın çalıştığı bilgisayarı ekleyin: Moonship kurulu bir Mac veya
Linux bilgisayar ya da giriş yapabildiğiniz herhangi bir bilgisayar.

- **Kod Tara:** Kodu bilgisayarda Settings › Computers and Phones’daki
  **Connect a Phone…** gösterir. Mac’te ikisi de sonra aynı rakamları
  gösterir; bunu orada onaylayın. Linux bilgisayar, oradaki parolanızı bir
  kez sorar.
- **Kod Gir:** Orada kopyaladığınız kodu ya da bir dosyayı alır.
- **Yakındakini Bul:** Bu ağdaki ve Tailscale’deki bilgisayarları listeler.
  Oradaki **Tailscale’e Giriş Yap**, Tailscale’in kendi sayfasını açar. Giriş
  yaptığınızda uygulama ağınıza kendisi katılır: oradaki bilgisayarları
  listeler ve onlara her yerden ulaşır. Telefonda Tailscale uygulaması ya da
  VPN gerekmez. Bu listenin altındaki ve Bilgisayarlar sayfasındaki
  **Tailscale** kimin giriş yaptığını gösterir, bağlantıyı kapatıp açar;
  **Çıkış Yap** da oradadır. Tailscale’deki bir bilgisayara ulaşılamadığında
  aynı düğme nedenin yanında durur. Tailscale’in kendi uygulamasıyla da önceki
  gibi çalışır.
- **Adres Gir:** Oradaki kullanıcınızı ve parolanızı ister. Parola yerine
  anahtar, port, ara bilgisayar, proxy ya da orada Moonship’ten başka bir şey
  açmak (kabuk, tmux, Zellij veya Herdr) **Ayrıntılar**’dadır. Telefon daha
  önce bağlanmadığı bir adreste bilgisayarın sizin olup olmadığını bir kez
  sorar. Onu bundan sonra tanır; yerine başka bir bilgisayar yanıt verirse
  durur.

Kod önce incelemeniz için gösterilir: **Bağlan**’a basmadan hiçbir şey
eklenmez, hiçbir yere bağlanılmaz.

Telefon bundan sonra bilgisayarı kendisi bulur: aynı ağda, Tailscale üzerinden
ya da oradaki yönlendirici izin veriyorsa dışarıdan. Telefon Wi-Fi’dan mobil
veriye geçip geri döndüğünde açık olan her şey sürer, parola bir daha
sorulmaz. Daha önce bağlanmış bir telefon da, hem uygulama hem bilgisayardaki
Moonship 0.58 ya da sonrası olunca buna kendiliğinden geçer; daha eskisine
önceki gibi ulaşılır.
[Birbirlerini nasıl buldukları](../docs/bridges.md#how-they-find-each-other)
(İngilizce).

### Bütün bilgisayarlarınız

Bir bilgisayara bağlı telefon, o bilgisayarın bağlı olduğu bütün ötekilere de
kavuşabilir. Ajanlarınızın üstündeki satırda ya da haritada **Tümünü Ekle**’ye
dokunun: parola da adres de sorulmaz. Terminal’ler, sohbetler, dosyalar ve
sunucuların sayfaları her bilgisayardaki gibi buradadır. Aradaki bilgisayar
üzerinden gelirler; o açıkken onlar da vardır. O uyuyorsa satırı, ötekilere
onun üzerinden ulaşıldığını söyler. Ekranlar bunun dışındadır: telefon
yalnızca doğrudan ulaştığı bir Mac’in ekranlarını gösterir.

**Diğer → Bilgisayarlar** bir haritayla başlar: altta bu telefon, üstünde
bilgisayarları ve her birine bir çizgi. Yeşil bağlı, kesikli sarı bağlanıyor,
gri şu an bağlı değil demektir. Artı işaretli soluk bir bilgisayar, başka bir
bilgisayarınızda olup bu telefonda olmayandır; eklemek için dokunun. Telefona
bir ad vermek için telefona dokunun; bilgisayarlarınız da bu adı gösterir.

Haritanın altında her bilgisayar, durumu ve gereken tek şeyle durur. Satırına
dokununca sayfası açılır: hangi yoldan bağlı olduğu, adı ve adresi, giriş,
Tanılama, **Bağlantıyı Kes** ve **Bilgisayarı Kaldır…**; bağlantıyı neyin
taşıdığı da **Ayrıntılar**’dadır. Başka bir bilgisayar üzerinden bağlı olana
**Adresini Girin…** ile kendi adresini verebilirsiniz. Aynı bilgisayar olarak
kalır, ona yazdıklarınız da durur; öteki bilgisayar olmadan da buradadır.
Ulaşılamayan bir bilgisayarda **Neden Bağlanamıyorum?** neyin denendiğini,
neyin yanıt verdiğini ve neye bakacağınızı söyler.

Bir bilgisayarı kaldırmak bu telefonu oradan da kaldırır ve yalnızca onun
üzerinden bağlı olanları yanında götürür. Sohbetleri için yazıp seçtiğiniz ve
göndermediğiniz her şey de onunla gider. Telefon bilgisayarda kaldırıldıysa
bunu söyler ve **Yeniden Bağla**’yı gösterir. Bilgisayar telefonu, oradaki
Settings › Computers and Phones’da onun için **Remove…**’a basana kadar içeri
alır. (0.58’den önceki bir Moonship’i olan Mac, özel ağlarda ve Tailscale’de
en çok 90 gün.)

Bir ajan, telefonda hangi bilgisayarların olacağını değiştirmek isteyebilir.
Soru hem orada hem telefonlarınızda çıkar ve neyin değişeceğini söyler; ilk
yanıt geçerlidir. Yanıtlamadan kapatırsanız hiçbir şey değişmez;
ajanlarınızın üstündeki satır sizi soruya geri götürür.

## Liste

**Ajanlar**, bütün bilgisayarlarınızın tek listesidir. En son yazdığınız proje,
hangi bilgisayarda olursa olsun, en üsttedir; yazdığınız anda oraya çıkar.
Ajanların orada yaptıkları ya da başlattıkları da sizin bir yere yalnızca
bakmanız da sırayı değiştirmez.
Kapattığınız ya da listeden kaldırdığınız bir konuşma projesini artık üstte
tutmaz. Yanındaki yerler: sizi kimin beklediği ve neler olduğuyla
**Bildirimler**, zamanlanmış işlerle **Görevler** ve pull request’ler,
projeler, bilgisayarlar, kullanım, güncellemeler ve ayarlarla **Diğer**.

Bir proje, oraya son yazdığınızdan sonra on iki saat açık durur; içindeki bir
ajan çalışıyor, soruyor, hata vermiş ya da okumadığınız bir yanıt bırakmışsa
daha uzun. Sonra tek satır olur; satırda içinde kaç iş olduğu ve oraya ne kadar
önce yazdığınız görünür. Siz uygulamayı kullanırken hiçbiri kendiliğinden
kapanmaz. Açık da olsa kapalı da olsa adına dokununca kaldığınız yere, en son
yazdığınız konuşmaya gidersiniz. Konuşması olmayan projede yeni işin yazıldığı
sayfa açılır; dokunmak hiçbir şey başlatmaz. Projenin karesine dokunmak onu
yalnızca açar ya da kapatır ve bu, oraya yazana kadar böyle kalır. Kapalı bir
projenin işareti sizi bekleyen ajana götürür.

Projenin işleri adının altında, bir adım içeride durur; en son yazdığınız en
üsttedir. On iki saattir yazmadıklarınız **6 tane daha** gibi tek bir satırın
arkasındadır. Her konuşma ajanının işaretiyle başlar; hesabı orada yeni işlerin
başladığı hesap değilse işaret o hesabın rengindedir. Adı burada, sekmesinde ve
sohbetinin üstünde aynıdır. Satırın sonunda nasıl gittiği görünür: çalışırken
bir halka, sizi beklerken turuncu bir işaret, bitip okunmadıysa yeşil bir onay,
hata verdiyse kırmızı bir işaret ya da oraya ne kadar önce yazdığınız. İkinci
satır yalnızca size bir şey söylendiğinde gelir: bir soru, okumadığınız bir
yanıt, bir hata. Bir ajanın açtığı Yardımcı onun altında durur.

Projenin kendi klasöründeki konuşmaların hepsi aynı hizada durur; kapattığınız
listeden çıkar. Dal, dosyaları için kalır. Kendi
dalında tek başına çalışan konuşmanın adından sonra bir dal işareti vardır.
Birden çok konuşması olan dalın kendi satırı olur: adı sizin o işe verdiğiniz
ad, yoksa dalın adıdır; konuşmaları onun altında durur. Projenin adının yanında
klasörünün dalı, main ya da master değilse yazar.

Birden çok bilgisayarınız varsa her projenin adının yanında bilgisayarının adı
da yazar. Yanıt vermeyen bir bilgisayarın projeleri yerinde kalır, soluktur ve
bilgisayarının işaretinin üstü çizilidir: birine dokunun, bilgisayar yanıt
verir vermez açılır.
Bağlantısını kestiğiniz bilgisayar, **Diğer › Bilgisayarlar**’dan yeniden
bağlayana kadar listeden çıkar. **Projesiz**, bir bilgisayarda hiçbir projeye
ait olmadan çalışanları tutar; klonlanan bir projenin de ne kadarının geldiğini
söyleyen bir satırı vardır. Gelmeyen projenin satırı nedenini ya da onu sizin
durdurduğunuzu söyler.

Bir projeye uzun basınca **Yeni İş…**, onu ötekilerin üstünde tutan **En Üste
Sabitle** ve listenin sonundaki **Arşivlenenler** satırına koyan **Arşivle**
çıkar; **Geri Yükle** oradan geri getirir. Bilgisayar ikisini de bütün
pencereler ve telefonlar için tutar. Bir adın ardındaki küçük raptiye onu üstte
sizin tuttuğunuzu söyler: ötekilerin üstünde bir proje ya da projesinin başında
bir iş. Arama alanı çalışma alanlarını, sekmeleri,
açık dosyaları, konuşmaları ve bilgisayarları bulur. Satırı sağa kaydırınca
**Bitti**, sola kaydırınca **Ertele** ve **Arşivle** çıkar: projenin
klasöründeki bir konuşma tek başına, bir dal kendi satırından, içindekilerin
hepsiyle kalkar. Uzun basınca bunların yanında Yeniden Adlandır…, Uykuya Al,
Yeni Sekme ve Buradan Yeni Çalışma Alanı… da gelir. En sonda bir konuşma için,
satırının başka sekmeleri de onunla kapanacaksa önce soran **Kapat**, bir dal
için **Sil…**, bir proje için **Moonship’ten Kaldır…** vardır.

İşi biten bir ajan, sekmesi açık durdukça belleği tutar. Satırına uzun basınca
ya da oturumunun **…** menüsünde çıkan **Uykuya Al** programını bitirir;
sekmesi, soluk duran son ekranı ve konuşması kalır. Satırında bir ay, yanında
“Uykuda” ile son sözü durur. Bakmak ya da dokunmak onu uyandırmaz.
**Uyandır**, Terminal’inde Return ya da sohbetine yazdığınız bir mesaj onu aynı
konuşmada, kaldığı yerden geri getirir. Moonship yalnızca bir şey kaybolacaksa
önce sorar: yazıp göndermediğiniz sözler, çalışır durumda bıraktığı bir komut
ya da bir döngü. Bir çalışma alanının menüsündeki Uykuya Al oradaki ajanları,
bilgisayarın sayfasındaki **Boştaki Ajanları Uykuya Al** ise boştaki bütün
ajanları birlikte uykuya alır; bir şeyi kaybolacak olan uyanık kalır.
Uyuyan bir ajan, bilgisayar yeniden başlasa da uyumayı sürdürür. **Ertele**
başka bir şeydir: satır bir süre için kalkar, ajan ise çalışmayı sürdürür.
**Şimdi Geri Getir** o satırı geri getirir.

## Ajanı yanıtlama

Bekleyen, hata veren ya da biten satıra dokunun: çalışma alanı o ajanın
sekmesinde açılır. Öbür satırlar son kullandığınız sekmeye döner. Terminal’e
yazın ya da altındaki tuşları kullanın: önce Yaz…, Fotoğraf…, Dosya… ve
Yapıştır’ı açan **+**, sonra esc, tab, ctrl; gerisi kaydırınca gelir. ctrl’ye
iki kez dokunmak onu kilitler. Oklar, hep görünen tek bir tuştadır:
istediğiniz yöne sürükleyin, uzağa çektikçe hızlanır; kenarına dokunun veya
basılı tutun; ortasına dokununca dört ok, tuşların yerine gelir. Üstünden
hızla kaydırmak hiçbir şey göndermez. Yapıştırdığınız birden çok satır, siz
gönderene kadar orada bir alanda bekler. Ajanlar arası bir konuşma
(`moonship ask`), öbürleri gibi okuyup yanıtladığınız bir sekmedir.

Sekmeler üstte dizilir. **+**, o bilgisayardaki ajanların bütün profillerini,
her birinin planında kalanla birlikte, sonra Terminal’i ve Tarayıcı’yı
gösterir. Bir profile dokununca ajan ayarlandığı gibi başlar. Planı dolmuşsa
yerine, satırında adı geçen başlar ve yeni sekme bunu söyler. **Seçeneklerle
Aç…** önce, projenin yoksa bilgisayarın varsayılan ajanıyla açılan tek bir
sayfada sorar: ajan, bu başlatma için modeli ve çabayı, telefonun yeni iş için
de hatırladığı **Sohbet** ya da **Terminal** seçimi ve planının bütün
sınırları. Profiller bir bilgisayarda, **Agents**’ta eklenir ve değiştirilir.
**Konuşmayı Sürdür…** o bilgisayardaki ajanların sakladığı konuşmaları, önce
bu projeninkileri, üstünde bir aramayla listeler: dokununca konuşma, ajanı
yapabiliyorsa sohbet olarak sürer; uzun basınca bir Terminal’de açılır. İki
harften sonra başlıkların altında **Konuşmalarda söylenenler** gelir: sözün
geçtiği her satır, kimin söylediği ve hangi konuşmada olduğu. Aramayı
bilgisayar yapar.

**…** içinde Değişiklikler, Dosyalar, Pull Request ve Bul, sonra Tarayıcı,
Ekranlar ve Tam Ekran, bir sohbette bunların yerine Eylemler ve Hakkında, en
sonda da Yeniden Adlandır…, Terminal Numarasını Kopyala, Uykuya Al ve Sekmeyi
Kapat bulunur. Bir ajan bir başkasına o numarayla sorar: `moonship ask @20`.
Kapatmak yalnızca bir şey kaybolacaksa sorar: çalışan bir program, siz
alıkoymazsanız onunla birlikte kapanan yardımcıları ya da göndermediğiniz
sözler. Sonra birkaç saniye, listenin üstünde de, **Geri Al** durur. Başka bir
işe ya da başka bir uygulamaya geçerseniz sekme hemen kapanır; önce bağlantı
koparsa telefon sekmenin kapatılmadığını söyler.

**Eylemler**’de projenin komutları durur. Çalışan biri, bilgisayarda
başlatıldıysa da, sunucusunun portuyla yazılır: “Dev · 21340”. **Aç**
sayfasını gösterir.

## Sohbet

Sohbet olarak çalışan bir ajan telefonda Terminal istemez: yanıtları
metindir, biten bir turun adımları da dokununca açılan tek satırdır. Bir şey
sorduğunda kart komutun veya değişikliğin tamamını gösterir; **İzin Ver**,
sonunu gördükten sonra çalışır. Alana yazın, **+** ile fotoğraf ve dosya
gönderin: bir resim sözlerinizin üstünde olduğu gibi durur, gitmeden önce
dokununca büyür. Ajan çalışırken **Şimdi Gönder** sözünüzü o tura katar, yanındaki
**Sıraya Al** turun bitmesini bekletir. O sırada söz okumayan bir ajanda
yalnız Sıraya Al vardır. Bekleyen birkaç mesajdan birini basılı tutup
sürükleyerek sırasını değiştirirsiniz; birine dokununca **Düzenle**,
**Kopyala** ve **Gönderme** çıkar. Sondaki düğme ajanı durdurur. Alandaki ajan
işareti modu, modeli ve ajanın neler yapabileceğini değiştirir. Bağlantı yokken
yazdığınız telefonda bekler, orada değiştirilip geri alınabilir ve bir kez
gönderilir. Bilgisayar, masaüstü penceresi ve telefon aynı konuşmayı gösterir;
ilk verilen yanıt geçerlidir.

Gönder’in yanındaki mikrofona dokunup konuşun: sözleriniz siz söyledikçe
alanda, imlecin durduğu yerde belirir; o sırada elle yazmayı da
sürdürebilirsiniz. Çubuklar sesinizin ne kadar yüksek duyulduğunu gösterir.
Mikrofona bir daha dokunmak dinlemeyi bitirir, **✕** söylediklerinizi geri alır,
**Gönder** de son sözcükleri bekleyip gönderir. Aygıt, Türkçe ve İngilizce başta
olmak üzere birçok dili kendisi duyar, bu yüzden söyledikleriniz ondan çıkmaz;
bir dilin ilk kullanımda indirilmesi gerekebilir. Başka bir dil için mikrofonu
basılı tutun. Bir arama, kilit ya da başka bir uygulama dinlemeyi bitirir, o ana
kadar söyledikleriniz alanda kalır. Yeni iş sayfasında da aynı mikrofon vardır.

Bir yanıtın altındaki **…** içinde **Sesli Oku**, yanıtı aygıtın kendi sesleriyle,
her tümceyi kendi dilinde okur; hiçbir şey dışarı gönderilmez. Okunan sözcük
aydınlanır, sohbet de siz kaydırmadıkça onunla ilerler: **Okunan Satıra Git** sizi
geri götürür. Bir sözcüğe dokunursanız oradan sürer. Alanın üstündeki çubuk
duraklatır, hızı ayarlar ve bitirir. Kodun yalnızca kaç satır olduğu, dosyanın da
adı söylenir. Sohbetten ayrıldığınızda ya da aygıtı kilitlediğinizde duraklar,
konuşmaya başladığınızda biter.

Sizi bilgisayarlarınızdan biri de, kendi penceresini dinlediği gibi, dinleyebilir:
**Ayarlar › Konuşarak Yaz** içindeki **Dinleyen**’den seçin. Orada kimin dinlediği
de yazar: yalnızca o bilgisayarda çalışan bir model ya da anahtarı orada duran bir
hizmet. Ses ona kendi bağlantınızdan gider. Bağlantı koparsa telefon kaydetmeyi
sürdürür, bilgisayar dönünce hepsini dinler; yazıya dökülemeyen ses **Tekrar Dene**
için alanın yanında kalır. O bilgisayar bağlı değilken telefon kendisi dinler ve
bunu söyler.

Gönderdiğiniz mesaj en üste çıkar, yanıtı altına yazılır: böylece onu başından
okursunuz. Alttaki ok sona götürür ve oradan sonrasını izler. **Hakkında**’daki
**Son Mesajınızda Aç** ile bir sohbet açılırken de böyle durur. iPhone’da siz
okudukça üstteki sekmeler çekilir, yazıya yer açılır; biraz yukarı kaydırınca
geri gelirler.

Konuşulanlar telefonda da, yalnızca bu aygıtta açılabilecek biçimde şifreli
saklanır. Bu yüzden açtığınız bir sohbet, uygulama yeniden başlamış ya da
bilgisayarına ulaşılamıyor olsa da hemen karşınızdadır: yeni olan gelene dek
daha soluk durur, ne kadar eski olduğu da alanın üstünde yazar (“10:32
itibarıyla”). O sırada yazdığınız mesaj bekler ve kendiliğinden gider; sohbet
bu arada ilerlemiş olabileceği için dokunduğunuz başka hiçbir şey sonradan
yapılmaz: bu size söylenir, siz de yeniden dokunursunuz. Saklanan, her sohbetin
son bölümüdür; bir bilgisayarın en son baktığınız altmış sohbeti için geçerlidir
ve bilgisayarı kaldırdığınızda hepsi silinir.

Ajan bir kerede birkaç şey sorduğunda kısa adları kartın üstünde, her biri
yanıtınızla birlikte durur: birine dokununca, sırası gelmeden de, ona
gidersiniz. **Sonraki** henüz yanıtlanmamış olana götürür, **Yanıtla** hepsini
birden gönderir. Bir sorunun altına yazdığınız kendi yanıtınızdır ya da
yaptığınız seçime bir nottur; seçime bir daha dokunmak onu geri alır. **+**
yanıtla birlikte fotoğraf ya da dosya verir. Kartı okuyla katlarsanız alan bir
mesaj içindir. Soran bir alt ajansa adı ayrı bir satırda yazar; dokununca
adımına gidersiniz.

Ajanın MCP ile çalıştığı bir sunucu da soru sorabilir; o zaman kartta
sunucunun adı yazar. Evet ya da hayır isteyene **Kabul Et** ya da **Reddet**
dersiniz. Daha fazlasını isteyen için **Doldur…**, her şeyin kendi satırında
durduğu bir form açar: sunucunun yazdıklarını değiştirebilirsiniz, uymayan
kendi satırının altında söylenir, doldurduklarınız siz gönderene ya da kart
gidene kadar kalır. Oturum açmanız istenen bir sayfanın önce tam adresi ve
sitesinin adı gösterilir. **Sayfayı Aç** onu kendi tarayıcınızda açar,
**Bitti** de sunucuya orada işinizin bittiğini bildirir.

Bir anahtara, parolaya ya da belirtece ihtiyaç duyan ajan bunu kendi kartında
ister. Oraya yazdığınız nokta nokta durur; göz simgesi onu gösterir, parolalarınız
alanı kendisi doldurabilir. **Kaydet** onu bir kez, ajanın çalıştığı bilgisayara
gönderir: orada komutlarının bir gün boyunca okuyabildiği özel bir dosyada durur.
Hiçbir mesajda, taslakta ya da uygulamanın resminde yer almaz; sohbette adı kalır:
“Gizli tutuldu: npm token”. Böyle bir kart beklerken mesajınıza yapıştırdığınız
anahtar karta konur. Ajan artık istemiyorsa yazdığınız da kartla birlikte gider.

Ajanın sizden başka bir yerde beklediği iş, örneğin bir siteye giriş, alanın
üstünde bir satırda durur: “Sizi bekliyor: App Store Connect’te oturum açın”;
yanında **Aç** ve **Bitti** vardır. Liste de aynısını söyler; ajanın kendi
Terminal’inin üstündeki satır sohbetine götürür. Ajanınızın yardım istediği başka
bir ajan da size soru sorabilir: “Codex soruyor: Hangi renk?”. **Göster** kartını
açar: kendi sözlerinizle yanıtlar, sohbetine gider ya da onu durdurursunuz.
Sohbetin alanına yazdıklarınız yine kendi ajanınıza gider.

Claude Code ile bir konuşmanın tamamı başka yerde devam edebilir. Sohbetin **…**
menüsündeki ya da bir sınırın durdurduğu yerdeki **Work olarak Sürdür…**, bir
kopyasını başka bir hesabınızla açar; **studio Üzerinde Sürdür…** onu koduyla
birlikte başka bir bilgisayara götürür. Önce nelerin gittiği, nelerin kaldığı ve
neye mal olduğu söylenir; anahtar içerebilecek bir dosya, siz birlikte
göndermedikçe kalır. Alanın üstünde ne kadar yol aldığı **Burada Kalsın** ile,
ardından nerede devam ettiği **Aç** ile durur. İlk konuşmaya bundan sonra
yazdığınız bir kez sorulur, çünkü diğerinin ondan haberi olmaz. Başka bir
bilgisayara ihtiyaç duyan ajan da bunu sizden isteyebilir.

Yarıda kalan bir tur, nedenini tek cümleyle söyler; işe yarayacak olan da
yanında durur: **Giriş Yap**, **Sürdür**, **Özetle**, **Model Seç…** ya da
**Başka Bir Ajanla Sürdür…**, yalnızca yapılabilecek olanlar. Ajanın kendi
sözleri altında daha küçük yazar, dokununca tümü açılır. Bir plan dolduğunda
alanın üstündeki kart bunun kimin planı ve hangi sınırı olduğunu, ne zaman
yenileneceğini söyler. **14:00’te Sürdür** ajanın o saatte bir kez kendisinin
devam etmesini sağlar, telefon yanınızda olmasa da; **Şununla Sürdür…** hemen
başka bir hesapla ya da ajanla devam eder; **14:00 Olana Kadar Ertele** de
konuşmayı o süre boyunca listeden kaldırır.

Konuşmanın son satırı ajanın şu an ne yaptığını ve bunun ne kadardır sürdüğünü
söyler. Düşündüğü de böyle bir satırdır; dokununca sözleri açılır. Ajan bir
yapılacaklar listesi tutuyorsa liste, hangi adımda olduğu ve ne kadarının
bittiğiyle (“2/5”) alanın üstünde durur; dokununca orada açılır. Yanında kendi
kendine çalışanlar, yani alt ajanlar ve arka plandaki komutlar, durdurma
düğmeleriyle durur. **Hakkında**’da işi göstermenin burada anlatılandan başka
iki yolu daha vardır: **Tüm Adımlar** ve **Yalnızca Mesajlar**.

Ajanın söylediği iki söz arasında yaptıkları tek satırdır: **2 dosya düzenledi,
3 komut çalıştırdı**. Dokununca adımları açılır; süren, soran ya da hâlâ
başarısız olan göz önünde kalır, bir dosyanın art arda düzenlenmesi de tek
satırda durur. Üç ya da daha çok alt ajan tek satırın altında, her biri
kendisine verilen işle, şu an ne yaptığı ya da ne ile döndüğüyle birlikte
yazar. Onlar döndükçe Claude Code kendiliğinden sürdürüyorsa bunların hepsi,
onları gönderen turla birdir: üstlerinde tek satır durur ve sonuncusu bitene
dek saymayı sürdürür. Çalışırken gönderdiğiniz bir mesaj uzun bir turu böler:
ardından yapılanlar onun altında kendiliğinden katlanır: **2 dk daha çalıştı ·
14 adım**.

Bir alt ajana dokununca söylediği ve yaptığı her şey kendi başına bir konuşma
olarak açılır: ondan istenen, geldikçe adımları ve sözleri, sonunda ne ile
döndüğü. En altta nasıl olduğu ve ne kadardır sürdüğü durdurma düğmesiyle,
onun altında türü, modeli, kullandığı token ve araç sayısı yazar. Ona kimse
yazmaz; sorduğu şey sohbette sorulur. Başlık ana ajana ya da ötekilere götürür,
kendi başlattığı bir alt ajan da aynı biçimde açılır. Bilgisayarda daha eski
bir Moonship varsa ya da ajan bunların hepsini söylemiyorsa raporu eskisi gibi
satırının altında açılır.

Bir adıma dokununca açılır. Bir komutun yazdırdıkları orada Terminal’deki gibi
kendi renkleriyle durur, uzun satırlar altta sürer; komut çalışırken son
satırları, kendi kendine çalışanların listesinde de, altında görünür. Bir
düzenleme değişikliğin tamamını, satırın içinde yeni olanı işaretleyerek
gösterir; dosyayı açmak için üstündeki adına dokunun. Okunan bir dosya tam o
satırlarıyla, bir arama bulduğu yerlerle, bir sunucunun aracı kendisine verilen
ve geri gelenle, bir web araması da sayfalarıyla açılır; bir satıra ya da yere
dokununca dosya orada açılır. Komutu, yazdırdıklarını ya da ikisini birden
kopyalamak için adımı basılı tutun.

**…** menüsündeki **Bul**, katlanmış yerleriyle birlikte bütün konuşmaya bakar:
en yeni eşleşmeden eskilere gider, eşleşmenin olduğu yeri açar ve sözleri
renklendirir. **Hakkında**’daki **Mesajlarınız** orada yazdıklarınızın hepsini,
en yenisi başta listeler; birine dokununca o mesaja gidersiniz.

Bir sözü basılı tutup işaretleyin, isterseniz çevresini de katın:
**Alıntıla** onu alana koyar. Bir yanıtın altındaki **…** ne zaman
söylendiğini gösterir; **Yanıtla**, **Buradan Çatalla** ve **Başka Bir Ajanla
Sürdür** oradadır. Yapıştırdığınız uzun bir metin, sözlerinizin yanında bir
dosya olur: dokununca okur ya da **Metne Çevir** ile söze döndürürsünüz. Ajan
izin veriyorsa başına “!” yazdığınız satır komut olarak çalıştırılır.

**@** ile projenin bir dosyasını, **/** ile bir komutu ya da beceriyi adıyla
yazarsınız, sözlerinizin neresinde olursanız olun. Alanın üstündeki liste onu
adının bir parçasından bulur, adındaki boşluktan sonra da; dokunduğunuz,
yazdığınızın yerine geçer. Bir mesajın içindeki **/model** ve **/plan** hemen
yapılır, mesaj olduğu gibi kalır. Bir listede Return sıradaki maddeyi ya da
numarayı açar, boş bir maddede listeyi bitirir.

**@** yalnızca dosyaları göstermez: o bilgisayardaki başka bir konuşmayı, açık
olsun kapalı olsun, başlığından bulur; projelerden birini ya da bir ajanı da.
Yazdığınız ajana o konuşmayı okuyan komut ya da o klasörün yolu gider.
Sözlerinizin andığı şey orada işaretiyle tek parça durur, dosyalar yolları
olmadan: bir geri silme onu bütün olarak çıkarır, imleç üstünden geçer, yazarken
dokunursanız dosya ya da o konuşma açılır. Kopyaladığınız ve ajanın okuduğu,
sözlerinizin yazdığınız hâlidir.

Claude Code’un kendi Terminal’ine yazılıp gönderilmeyen, alanın üstünde bir
satırda durur; **Buraya Al** onu alana taşır. Boş alanda Claude Code’un sırada
önerdiği söz görünür; sonundaki ok onu alana koyar. İkisi de bir şey göndermez.

Bir yanıtın andığı dosyaya, örneğin `src/draw.rs:12`, dokununca dosya o
satırında açılır. Birden çok deposu olan bir projede kendi deposunda açılır.
Bir PDF, tablo ya da film ile projenin dışındaki bir dosya, bakmanız için
telefona getirilir, en çok 64 MB; oradan paylaşabilir ya da kaydedebilirsiniz.

Gönderdiğiniz bir dosya mesajınızla birlikte adı, türü ve boyutuyla durur.
Açmak için dokunun; paylaşmak ya da yolunu kopyalamak için basılı tutun.
Telefona bir kez getirilir, ne kadarının geldiğini söyler ve yeniden
dokununca durur.

Biten bir yanıtın altında turun değiştirdiği dosyalar, her biri adı, eklenen
ve çıkarılan satırlarıyla durur: birine dokununca o turun dosyada ne
değiştirdiğini, üstlerindeki satıra dokununca hepsini görürsünüz. Yanında turda
neyin çalıştığı yazar: **42 test geçti**, **43 testten 1’i başarısız** ya da
**Testler son değişiklikten önce geçti**. Dokununca **Neler Çalıştı** açılır:
her test, derleme ve denetim nasıl bittiği ve ne kadar sürdüğüyle, öbür
komutlar, resimler ve kayıtlar, bir de izin verdikleriniz. Birine dokununca
bütün çıktısı, öbür komutlara dokununca turdaki yerleri açılır. Bunlar ajanın
söylediklerinden değil, çalıştırdıklarından okunur. Moonship’i eski olan bir
bilgisayar bunları bildirmez.

Ajan planına başlayıp başlamayacağını sorduğunda planın bir satırına dokunun
ve ajanın bununla ilgili ne bilmesi gerektiğini yazın; açılan sayfada başka
bir satıra dokununca aradakiler de seçilir. Notlar bu telefonda, satırlarının
altında bekler; bağlantı gerekmez. Kart, yanıtınızla kaç notun gideceğini
söyler ve başa **2 Notla Plana Devam Et** düğmesini koyar; onay verirseniz de
notlar birlikte gider. Plan önce başka bir yerde yanıtlandıysa yazdıklarınız
alanda durur.

Son mesajınızın yanındaki kalem ya da basılı tuttuğunuz başka bir
mesajınızdaki **Buradan Düzenle**, konuşmayı o mesajın öncesine döndürür ve
sözlerini alana koyar. Yeni bir şey gönderene kadar sohbetteki **Geri Al**
hepsini geri getirir. Kendi Terminal’inde çalışan bir ajan da bunu yapar ve
Terminal’inde görünür. Yapamadığında alanın üstündeki satır nedenini söyler,
yanında Terminal’ine götüren bir düğme olur.

**Bağlam**, sohbetin Eylemler menüsündeki Paneller’den ya da `/context` ile
açılır: bunu bildiren her ajanda konuşmanın ne kadar dolu olduğunu, ajan
söylüyorsa neyin doldurduğunu da gösterir. **Alt Ajanlar** şu an çalışanları,
her birini durduran düğmesiyle, sonra bitenlerin hepsini listeler: birinin
başlattıkları onun altında, bir iş akışı da kaçının bittiğini söyleyen
aşamalarıyla durur; dokununca her birinin ne yaptığı açılır. Altlarında ajanın
burada iş verebileceği türler vardır: **Aç** türün dosyasını gösterir,
**Kullan** adını alana yazar, **Yeni Alt Ajan** projede bir tane oluşturur.
Yanıttan sonra çalışmayı sürdürürlerse alanın üstündeki satır kaç tane
olduklarını söyler. Şu an seçilemeyen bir model ya da mod soluk durur ve
nedenini söyler.

**MCP Sunucuları** aynı yerden ya da `/mcp` ile açılır ve her ajanın
sohbetinde o ajanın sunucularını listeler. Bilgisayarda tuttuğunuz listeden
olan “Listenizden” der; bu sohbette olmayan ne zaman geleceğini ya da neden
gelmediğini söyler. Ajan izin veriyorsa her biri oradan açılıp kapatılır.
Sunucuyu bilgisayarda, Settings › MCP Servers’da ekler, dener ve oturumunu
açarsınız.

Ajanın yanıtına çizdiği bir sayfa, örneğin bir grafik, sıralanan bir tablo ya da
bir taslak, yanıtın içinde adıyla, altında da kendi yüksekliğinde ve sizin
renklerinizle durur; bilgisayarı uzaktayken de oradadır. Üzerinde yukarı ya da
aşağı giden parmak sohbeti kaydırır, yana giden parmak sayfanın içinde geniş
olanı. Adına dokununca bütün ekranda, yer varsa sohbetin yanında açılır. Orada
iki parmakla yaklaşır; **…** içindeki **Sayfayı Paylaş…** onu her tarayıcının
açtığı bir dosya olarak, **Resmini Paylaş…** o anki hâliyle baştan sona bir resim
olarak gönderir. Sayfa ne telefonunuza ne bilgisayarlarınıza ulaşır; yalnızca
herkes için kod, biçim ve yazı tipi tutan altı yerden bir şey yükler. Uygulama
içindeki kodu bu yerlerle sınırlayamıyorsa kodlu bir sayfa **Sayfayı Göster**’i
bekler, bu da uygulama kapanana kadar o konuşmanın sayfalarını çizer. **Kopyala**
ve **Yanıtla** yalnızca çevresindeki sözleri alır. Bunun için bilgisayarda
Moonship 0.52 gerekir.

Yanıtta kod olarak duran bir HTML sayfasının **Önizlemeyi Göster** düğmesi vardır
(0.53): sayfa, kodunun yerinde göründüğü hâliyle durur. İçinde hiçbir betik
çalışmaz, onun için hiçbir şey yüklenmez.

Ajan, bilgisayarının tarayıcısında bir sayfayla çalışırken o sayfa sohbetin bir
köşesinde küçük durur (0.53). Başka bir köşeye sürükleyin. Dokununca tarayıcı o
sayfada açılır; **X** onu, ajan başka bir turda yeniden tarayıcıda çalışana kadar
kaldırır. Alanın, bir kartın ya da son satırın üstüne gelmez. Bir simülatör ya
da emülatör orada canlı durur ([Cihazlar](#cihazlar)).

Aynı iş birkaç ajana verildiyse alanın üstünde bu söylenir (0.53).
**Karşılaştır** her birinin neyi değiştirdiğini, son testlerini ve son yanıtını
gösterir. **Bunu Tut** diğerlerinde ne olduğunu söyler, bir kez sorar ve onları
arşivler: hiçbir şey silinmez, **Geri Al** onları geri getirir. Belleği azalan
bir bilgisayarda çok bellek kullanan ajan da orada söylenir; o anda
uyutulabiliyorsa yanında **Uykuya Al** durur. Birlikte başlayan alt ajanların hepsi
tek bir **Durdur** ile durur.

Ajanın Mermaid ile yazdığı diyagram ve TeX ile yazdığı formül, yanıtın içinde
resim olarak durur; telefonda çizilir, bağlantı gerekmez. Diyagrama ya da
**Büyüt** düğmesine dokununca bütün ekranda açılır, iki parmakla yaklaşır,
**Paylaş** ile gönderilir; **Metni Göster** metnini getirir. Çizilemeyen metin
olarak kalır ve nedenini söyler.

Yanıtın gösterdiği resim, yazıldığı yerde altındaki sözleriyle durur; yanıtın
başka sözlerle andığı resimler yanıtın altında küçük durur. Dokununca büyür,
kaydırınca konuşmanın öbür resimlerine geçer; basılı tutunca kopyalanır ya da
paylaşılır. Gösterilecek bir resim yoksa nedeni yazar. İnternetteki bir resim
nerede olduğunu söyler ve **Resmi Göster** ile gelir: bundan önce sunucusuna
hiçbir şey sorulmaz, çünkü sunucu yanıtı birinin okuduğunu öğrenirdi.

Yanıttaki bir dosyayı ya da bağlantıyı basılı tutunca menüsü açılır (0.53): açın,
tur onu değiştirdiyse değişikliklerini açın, yolunu ya da adresini kopyalayın veya
paylaşın. Yanıtın altındaki **…** içindeki **Paylaş…** yanıtın tamamını başka bir
uygulamaya gönderir.

Çekme isteği olan bir konuşma, onun ne durumda olduğunu alanın üstünde söyler (0.53):
denetimler, çakışmalar ya da hazır olduğu; yanında sıradaki iş için tek düğme durur.
**Düzelt** ve **Çöz** görevi okuyup göndermeniz için alana yazar, **Birleştir** önce
sorar. Claude Code’un üzerinde çalıştığı hedef **Hedefi Bitir** ile, açık yan sorular
da orada durur: birine dokununca oraya gidersiniz, **X** onu kapatır. **Hakkında**,
konuşmanın nereden geldiğini, buradan başlayanları ve başlattığı sunucuları listeler;
sunucuların yanında **Aç** ve **Durdur** vardır.

Sohbette iki parmakla yazıyı büyütür ya da küçültürsünüz (0.53). **Yazı Boyutu**, **Kod
Boyutu**, **Satır Aralığı**, **Yazı Tipi** ve **Kodu Kaydır** Hakkında’da durur ve bu
telefondaki bütün sohbetler için geçerlidir. Bir kod bloğunun başındaki düğme yalnızca
o blokta satırları kaydırır ya da kaydırmaz; uzun bir blokta bu baş gözünüzün önünde
kalır.

Alanın üstündeki bir alıntıya dokununca **Not Ekle…** ve **Söylendiği Yeri Göster**
açılır (0.53); not o alıntının altında gider. Gönderdiğiniz bir mesajdaki alıntı da
söylendiği yere götürür. Tek başına ya da `AD=değer` olarak yapıştırdığınız bir anahtar
adı ve son dört harfiyle durur: ajan nerede olduğunu öğrenir; anahtar ne taslakta, ne
mesajda, ne de başka bir aygıtta bulunur. Yalnızca uygulamanın belleğinde bekler;
uygulama yeniden başlarsa onu yeniden yapıştırın. Bir fotoğraf yüklenirken de
gönderebilirsiniz: mesaj, dosyaları gelince kendiliğinden gider, yazmayı sürdürürseniz
sizi bekler. En çok 50 MB’lık bir video da gönderilir; dosya olarak gider.

Uzun bir plan katlı durur, **Tümünü Göster** onu açar; **Projeye Kaydet** onu projeye
dosya olarak koyar, başka bir dosyanın yerini almadan önce sorar (0.53). Zamanlanmış bir
görevin gönderdiği tek satırdır, dokununca açılır. Ajanda varsa **Hızlı Kip** ve
**Ultracode**, modelin seçildiği yerde açılıp kapatılır.

Yeni iş, ajanını sohbet olarak başlatır. Terminal’ini isterseniz ajanın
yanındaki **Terminal**’i seçin; iş başlayınca telefon bunu hatırlar.
Sekmelerin **+** düğmesinde bu seçim **Seçeneklerle Aç…**
içindedir. Alanın ya da tuşların yanındaki yuvarlak düğme, katlanır bir
telefonda yanındaki **Sohbet** ve **Terminal**, aynı konuşmayı diğer
biçiminde sürdürür; kabukta elle açtığınız bir konuşmayı da. Ajan
çalışıyorsa önce sorar.

## Yeni iş başlatma

**Başlat**’ı basılı tutunca **Başlat ve Burada Kal** açılır (0.53): iş başlar, sayfa
sıradaki için boşalır. Uygulamanın simgesini basılı tutunca **Yeni İş** ve son üç
konuşmanız durur; uygulama kilitliyken adları yazmaz. Bir satırın menüsünde **Okunmadı
Olarak İşaretle** vardır; satırın sonundaki kalem orada bir taslağın beklediğini söyler.
Bir sohbetin başlığındaki menü onu en üste tutturur, erteler ya da bitti olarak işaretler.

Listenin üstündeki **+** içinde olduğunuz projenin yeni iş sayfasını, bir
projenin menüsündeki **Yeni İş…** o projeninkini açar. Sayfanın en üstünde işe
başlamanın üç yolu durur:

- **Mevcut Proje**, bilgisayarlarınızın herhangi birindeki bir projenizde
  çalışır. Adına dokununca liste açılır: yazarak bir projeyi, henüz proje
  olmayan bir klasörü ya da GitHub’daki bir deponuzu bulun veya bir deponun
  adresini yapıştırın. Altında **Klasör Aç…** ve **Depo Klonla…** durur.
- **Yeni Proje** yalnızca bir ad ister. Öteki projelerinizin yanında o adla
  boş, Git’li bir klasörü olur. Başka bir yerde olsun isterseniz yoluna
  dokunun.
- **Projesiz**, ev klasörünüzde ya da seçtiğiniz başka bir klasörde çalışır
  ve projelerinize bir şey eklemez.

Adın altında bilgisayar, klasör ve bilinmesi gereken bir şey varsa onu
söyleyen bir cümle durur. Düğmeye basana kadar hiçbir şey oluşturulmaz,
klonlanmaz ya da eklenmez; düğme de ne yapacağını söyler: **Oluştur ve
Başlat**, **Klonla ve Başlat**, **Ekle ve Başlat** ya da söz yazmadıysanız
**Oluştur**, **Klonla** veya **Ekle**. Yalnızca başlayacak olanda sohbetin oku
durur. Bir şey eksikse düğme sizi ona götürür: **Adını Yaz**, **Adı
Değiştir**, **Ona Geç**.

Başka bir bilgisayarda çalışmak için bilgisayara dokunun. Proje orada da varsa
iş oradaki klasöründe sürer. Yoksa oraya klonlanır ve sayfa neyin geride
kaldığını söyler: göndermediğiniz commit’ler, değişen dosyalar ve `.env` gibi
özel olanlar. Alışılmadık bir yerde duruyorsa **Orada Zaten Var…** ile
gösterin. Moonship’i eski olan bir bilgisayar bunu **Güncelle** ile söyler.

Klonladığınızın sohbeti hemen açılır: ne kadarının geldiği, **Durdur** ve
yazdıklarınız orada durur; klasör gelince hepsi sırasıyla gider. O zamana
kadar her birini değiştirebilir ya da geri alabilirsiniz. Klonlanamazsa ya da
siz durdurursanız sayfa, yazdığınız her şeyle ve nedeniyle birlikte geri
gelir. Ajan önce klasöre güvenip güvenmediğinizi sorar: soruda bilgisayar,
klasör ve geldiği adres yazar. Başka bir bilgisayarda kalan özel dosyaları
orada işaretleyebilirsiniz; telefon onları taşır ve hiçbirini kendinde
tutmaz. Moonship’in sizin için oluşturduğu klasör sorulmaz.

Bunların altında **Açık**, projenin klasöründe açık olan ve listede satırı
bulunmayan Terminalleri, **Sürdür** son konuşmalarını gösterir. Birine dokunup
sürdürün ya da ne yapılacağını yazıp gönderin.

Alanın üstünde işin nereye gideceği görünür. **Proje Klasörü** oradaki
dosyalarda çalışır: satırı dalı, kaç dosyayı değiştirdiğinizi ve şu an orada
kimin çalıştığını söyler. **Yeni Dal** kendi klasöründe başlar ve adını
yazdığınızdan alır; başka bir daldan başlamak için ona bir kez daha dokunun.
Profilleri, modeli ve çabayı menüsünde tutan ajanın yanında **Sohbet** ve
**Terminal** durur. Sayfa projenin varsayılan ajanı ve yeriyle, yoksa
bilgisayarınkilerle, o da yoksa klasörde açılır; bunlar bilgisayarda
Settings › Projects’tedir. Bir plan dolmuşsa sayfa yerine hangi hesabın
başlayacağını söyler ve o başlar. Yalnızca Terminal seçiliyse söz gerekmez:
klasörde bir sekme açılır.

Gönderdiğiniz, iş hazır olana kadar orada durur, sonra uygulama içine geçer;
sayfadan çıkarsanız listedeki satırı Başlatılıyor… der. Başlamayan bir iş,
yazdığınız her şeyi nedeniyle birlikte geri verir; satırına dokunmak da öyle.
Üç yol, projeler ve bilgisayarlar arasında geçerken sözleriniz sizinle gelir;
göndermediğiniz, yazıldığı yerde bekler, uygulama kapansa da. Görev desteği
olmayan bir bilgisayarda alan, işin adını alır.

### Bir konuşmayı projeye dönüştürme

Projesiz başlayan bir konuşma bir projede sürebilir. **Projeye Dönüştür…**
böyle bir konuşmanın **…** menüsünde, satırının menüsünde ve ajanın bir klasör
oluşturduğu yanıtın altında durur. Sayfada yazdıklarınızın yerinde konuşmanın
kendisi vardır ve nerede süreceği sorulur: şimdi çalıştığı ya da oluşturduğu
klasörde, olduğu gibi; yeni, boş bir klasörde; ya da **Ona Taşı** ile o
bilgisayardaki bir projenizde. Konuşma kendi bilgisayarında kalır.

Söylenenlerin tamamı onunla gider. Bunu yapamayan bir ajan konuşmanın özetiyle
sürdürür, sayfa da bunu önceden söyler. Ev klasörünüzde oluşturduğu dosyalar
orada kalır ve adlarıyla yazılır. Ardından konuşmanın altında artık nerede
sürdüğü, orada bir şey gönderilene kadar da **Geri Al** durur. Geri almak
taşımayı geri alır, dosyaları değil. Beklemekte olan bir mesaj öteki klasör
için yazıldığından **Gönder** ile bekler. Ajan çalışıyorsa ya da sizi
bekliyorsa menü önce neyin olması gerektiğini söyler. Kabuk için sayfa
açılmaz: durduğu klasör proje olur.

## İnceleme ve gönderme

**Değişiklikler**, oturumun **…** menüsünden onun üzerine açılır: dal ve
başlangıcı, pull request, değişen dosyalar ve dalın commit’leri. Alttaki tek
düğme sıradaki adımı söyler; diğer adımlar sayfanın kendi **…** menüsündedir.
Farkını görmek için bir dosyaya, dosyalarını görmek için bir commit’e
dokunun. Farkta bir satıra dokunup not yazın; **2 Notu Ajana Gönder** notları
ajana verir.

- **4 Dosyayı Commit Et…** mesajı altta açar; bilgisayarın önerdiği mesaj
  seçili gelir. Dosyaların yanındaki işaretler hangilerini alacağını
  söyler. Yarım bıraktığınız mesaj, döndüğünüzde yerindedir.
- **2 Commit’i Gönder** hemen gönderir; yalnızca kancalar çalışacaksa önce
  sorar.
- **Pull Request Aç…** başlık, metin ve taslak seçeneğini sorar ve hangi
  dala gideceğini gösterir. Pull request’in kendi sayfası vardır:
  denetimleri, yanıt bekleyen yorumlar, dosyaları, commit’leri ve
  birleştirilebildiğinde **Birleştir…**
- **Birleştirmeyi Sürdür** çakışan dosya kalmayınca gelir. Dosyanın satırında
  bir tarafı seçin, elle çözmek için dosyaya dokunun ya da hepsini bir ajana
  verin. İşaretleri kalmayan dosyada Çözüldü yazar.
- **Çalışma Alanını Sil…** önce neyin kalıcı olarak kaybolacağını, sonra
  orada hâlâ neyin çalıştığını, sonra neyin gidip neyin kaldığını söyler.

## Birden çok depo

Bir projenin birden çok Git deposu olabilir. Depolar bilgisayarda, pencereden
ya da `moonship projects repositories` ile eklenir; bilgisayarda görünür
görünmez telefona da gelir. Tek depoda bunların hiçbiri yoktur.

**Değişiklikler**’de her deponun bir başlığı vardır: adı, dosyaları ve
satırları, gönderilmeyi bekleyenler, pull request’i. Alttaki düğme bunlardan
biri içindir ve hangisi olduğunu söyler: “web: 3 Dosyayı Commit Et…”. Adı en
belirgin duran odur. Başka birini seçmek için başlığına dokunun, bir kez daha
dokununca katlanır. Bir dosyanın yanındaki işaret de deposunu seçer; dosyaya
dokunmak farkını açar ve hiçbir şey seçmez. Bir depoda hiçbir şey bırakmayan
commit, değişiklik olan sıradakine geçer. Yarım bıraktığınız mesaj kendi
deposunda bekler. Değişiklik olmayan depolar üçten çoksa tek satırda durur:
“Değişiklik olmayan 5 depo daha”.

**…** seçili deponun adımlarını, en sonda da hepsi için olanları tutar: **web
ve server: 4 Dosyayı Commit Et…** ve **web ve server: Gönder**. Yazdığınız
mesaj hepsine gider; boş bırakırsanız her biri kendi mesajını alır. İlk
reddeden depo işi durdurur; düğmenin üstündeki satır hangilerinin gittiğini,
neden durduğunu ve sırası gelmeyenleri söyler. Birkaç deponun satırlarına
yazdığınız notlar bir ajana tek mesajda gider.

Her deponun kendi pull request’i vardır, listelerde “server #8” diye geçer;
sayfası birlikte gittiği pull request’e götürür. Listedeki bir satır, önce
bakılması gerekenin işaretini taşır. **Dosyalar**’ın en üstünde depolar durur,
arama hepsinin içinde arar. Sohbette bir yanıtın altındaki düğme her birinde
neyin değiştiğini sayar: “web ve server: 6 dosya”. **Neler Çalıştı** bir
komutun hangi depoda çalıştığını yazar. Geri alınan bir mesaj, dosyaları ya
hepsinde geri alır ya hiçbirinde.

**Yeni Dal** dalı bunların birkaçında birden açar; her biri ötekilerin yanında
kendi klasöründedir ve ajan hepsinde çalışır. **Depolar** için ona bir kez
daha dokunun: her deponun bir işareti, sağında da başlayacağı dal vardır.
İşaretler bir sonraki işte bıraktığınız gibi gelir. Dışarıda bıraktığınız bir
depo sonra da katılabilir: işin satırına uzun basıp **Depo Ekle**’yi seçin.
**Sil…** her biri için neyin kaybolacağını, neyin gidip neyin kaldığını söyler.

## Tarayıcı ve Ekranlar

Tarayıcıda sayfa bütün ekranı kullanır, adres altta durur. iPhone’da her
şey o tek satırdadır: kapat, geri ve ileri, adres ve **…**. Duo’da Kapat,
**…**, geri ve ileri yan sütunda durur.

Başka bir adres ya da bilgisayardaki bir portu yazmak için adrese dokunun.
Yazarken liste açık sayfaları ve bilgisayarda çalışan sunucuları gösterir.
Aynı sunucudaki başka bir yol öndeki sayfada açılır; başka her adres, açık
olanların yanında kendi sayfasında açılır. Bir sayfayı kapatmak için
satırını kaydırın.

**Tarayıcı bilgisayarın ağından çıkar.** `localhost:3000` orada çalışan
sunucudur; yalnızca onun ağının ya da VPN’inin ulaşabildiği bir sayfa da
telefonda açılır. Hangi bilgisayar üzerinden gidildiği adresin altında yazar.
Bilgisayar bağlı değilken sayfaları yerinde kalır; yüklenemeyen bir sayfa,
bilgisayar döndüğünde kendiliğinden gelir.

**Başka bir tarayıcı profili tek dokunuş uzakta.** Adresin başındaki işaret,
sayfanın tarayıcı profilidir: dokunup bir başkasını seçin, sayfa onda yeniden
açılır. Bunlar bilgisayarın profilleridir, onun penceresinde gördüklerinizin
aynısı: Varsayılan, hiçbir şeyi saklamayan Özel ve sizin ekledikleriniz. Aynı
menüde **Kullanabilen Ajanlar**, **Bu Projede İş Kullan**, **Yeni Profil…** ve
bilgisayarın sayfasında da bulunan **Tarayıcı Profilleri…** vardır. Orada bir
profile ad ve renk verir, hangi ajanların kullanabileceğini, hangi projelerin ve
ajanların sayfalarını hep onda açacağını seçersiniz. Değiştirdiğiniz şey
bilgisayarda hemen değişir.

Bir siteye bir kez giriş yaparsınız: girişler telefonda, her bilgisayarın her
profili için ayrı tutulur; bilgisayardaki girişlerinizden de ayrıdır. Bir
profilin sayfasındaki **Bu Telefonda Çıkış Yap…** o profildekileri, bilgisayarın
sayfasındaki **Tarayıcı Verilerini Temizle…** hepsini kapatır; bilgisayarı
kaldırdığınızda da silinirler.

**…** menüsünde Yenile, Sayfada Bul ve Masaüstü Sitesi, sonra Paylaş… ve
**İşaretle ve Ajana Gönder**, en sonda Sayfayı Kapat vardır. Bir sayfa
yüklenemediğinde adresin üstündeki tek satır nedenini ve geri dönüş yolunu
söyler. Bir sayfanın kendi sorduğu şey, başlığında sayfanın adresiyle,
sistemin sorusu olarak gelir.

Tarayıcı, bilgisayarda çalışan geliştirme sunucularını listeler; görmek için
birine dokunun. Satırını kaydırınca çıkan **Kapat** sayfalarını kapatır.

### Bağlantılar

Bir sohbette ya da Terminal’de `localhost:3000` gibi bilgisayarın kendi
sayfasına giden bir bağlantı hemen o tarayıcıda açılır. Öteki her bağlantı
için nerede açılacağı sorulur:

- **Bu Telefonda Aç**, onu telefonunuzdaki herhangi bir bağlantı gibi açar:
  ait olduğu uygulamada ya da oturumlarınızın açık olduğu kendi
  tarayıcınızda.
- Bilgisayarın adıyla **… Üzerinden Aç**, onu telefonda, bilgisayarın
  tarayıcısında açar.

Codex’in ya da bir MCP sunucusununki gibi sonunda bilgisayardaki programa dönen
bir giriş, her iki yolda da oraya kendiliğinden ulaşır.

Koduyla bağladığınız bir Mac’te bunun için Moonship 0.46 gerekir. Telefonların
onun üzerinden web sayfası açıp açamayacağı oradaki Settings › Computers and
Phones bölümünde bir anahtardır; siz kapatana kadar açıktır.

**Ekranlar** (bir Terminal’in **…** menüsünde) koduyla bağladığınız bir
Mac’in ekranlarını, pencerelerini, tarayıcı sayfalarını ve simülatörlerini
listeler; her biri canlı görünür.

**Denetimi Al** ile dokunuş tıklama, basılı tutulan parmak sağ tık,
gezdirilen parmak kaydırma olur. Satırın ilk düğmesi bunu sürüklemeye ya da
görüntünün altındaki bir izleme dörtgenine çevirir; ötekiler Mac’in
tuşları, metin alanı ve denetimin sonudur. Mac’i aynı anda tek aygıt
denetler: denetimi en son alan. Denetim, görüntü kesilince ve uygulamadan
çıkınca biter; Mac’te hiçbir şey basılı kalmaz.

## Cihazlar

Bir oturumdaki **+** altında ve bir Terminal’in **…** menüsünde duran
**Cihazlar**, bilgisayardaki simülatörleri ve emülatörleri nerede olursanız olun
canlı gösterir: ajanın derlediği uygulama, yapılırken elinizdedir (0.61). Bunun
için hiçbir şey kurulmaz; yalnızca bilgisayarda simülatör ya da emülatör varsa
görünür.
[Bütün ekranlardaki hâli](../docs/devices.md) (İngilizce).

Çalışan cihaz hemen öne gelir. İstediğiniz kadar parmakla dokunun, kenardan da
kaydırın. Düğmeleri altında, adlarıyla durur: iPhone’da **Ana Ekran**,
**Kilitle**, **Döndür** ve **Klavye**; Android’de **Geri**, **Ana Ekran** ve
**Son Açılanlar**; katlanan bir cihazda **Katla**. **Tam Ekran** yalnızca
görüntüyü bırakır. Telefon yan duruyorsa düğmeler görüntünün yanına, yarı
katlanmışsa öteki yarıya geçer.

**Klavye** ile telefonunuzun kendi klavyesinden, hangi dildeyse o harflerle
yazarsınız; üstünde oklar, Tab, Esc ve **Yapıştır** vardır. Bağlı bir klavye,
cihaza dokunduktan sonra ona yazar.

Çalışanlar görüntünün üstünde bir sırada durur; sol üstteki ok hepsini açar.
Başlatmak için birine dokunun. **Yeni Simülatör…** ve **Yeni Emülatör…**
bilgisayardaki türlerden ve sistemlerden birini oluşturur; satırı basılı tutunca
adı değişir, cihaz kapatılır ya da silinir.

Gerisi **…** menüsündedir: bağlantılar, izinleriyle birlikte uygulamalar,
paylaşılacak bir resim, ekranın filmi, bir Terminal’de günlük, açık ve koyu tema,
yazı boyutları, konumlar, Face ID ve daha fazlası. Resimler ve filmler bu
telefona gelir, nereye gideceklerini siz söylersiniz. **Görüntü Kalitesi**
bağlantıya kendisi uyar; **Az Veri** onu küçük tutar, veri tasarrufu açık bir
bağlantıda bu kendiliğinden olur. Bilgisayara ulaşılamadığında sayfa bunu
**Bağlan** ile birlikte söyler; bağlantı dönünce cihaz kendiliğinden yeniden
canlanır.

Sohbette ajan bir cihazla çalışırken o cihaz, tarayıcının sayfası gibi, sohbetin
bir köşesinde küçük ve canlı durur; orada çalıştırdığı adımın altında da
**Göster:** ve cihazın adı vardır. Dokununca burada açılır. Siz bir cihazı
kullanırken ajan başka birini gösterirse bunu tek satır söyler, sizinki yerinde
kalır.

Bilgisayarda Moonship 0.61 gerekir; ister Mac’in koduyla ister SSH adresiyle
bağlanmış olsun.

## Geniş ekranlar ve klavye

iPad’de veya açık bir katlanır telefonda liste solda kalır, sekmeler ve
Terminal tek bir kartta durur. Listenin üst satırındaki son işaret,
**Kenar Çubuğunu Gizle**, listeyi kaldırır: çalışma alanı bütün genişliği
alır. Aynı işaret, **Kenar Çubuğunu Göster**, o zaman çalışma alanının üst
satırının başındadır ve listeyi geri getirir. Yer varsa **+** ve **…** yanında
**Yan Bölmeyi Göster** durur: sağda **Değişiklikler**, **Pull Request**,
**Hakkında** ve **Dosyalar** bölmesini açar. Yer yoksa bunlar Terminal’in
yerine açılır. Aygıtı katlasanız, çevirseniz ya da uygulamayı kapatsanız da
ikisi bıraktığınız gibi kalır. Kitap duruşunda her yarı menteşenin kendi
tarafında kalır.

Klavyeyle: ⌘N yeni iş, ⌘T yeni sekme, ⌘W sekmeyi kapat, ⌘P ara, ⌘J sıradaki
bekleyen ajan, ⌘F bul, ⌘1–9 ve ⇧⌘[ ⇧⌘] sekmeler, ⌥⌘G Değişiklikler, ⇧⌘C
kopyalama modu. Bir sohbette Return gönderir, ⇧Return yeni satır açar, Esc
ajanı durdurur, boş alanda ↑ son mesajınızı geri getirir.

## Diğer

**Pull Request’ler** çalışma alanlarınızda açık olanlardır. **Projeler** bir
klasörü proje olarak açar; satırı kaydırınca adı değişir ya da Moonship’ten
kalkar. Tek bir soru hangi sekmelerin kapanacağını, hangi satır ve ayarların
gideceğini söyler; dosyaları kalır. **Kullanım** her planda kalanı gösterir:
her sınırın çubuğu, eşit bir hızın nerede duracağını gösteren bir çizgi ve
sınırın ne zaman yenileneceği. **Güncellemeler** her bilgisayardaki
Moonship’in ve ajanların sürümünü gösterir ve günceller: birini ya da **Tümünü
Güncelle** ile hepsini. İstedikleriniz, uygulamayı kapatsanız da orada sürer.
**Kendiliğinden Güncelle** baştan açıktır: bilgisayar yeni sürümleri kendisi
kurar, Diğer’deki satır da yalnızca size kalanları sayar. **Ajanlarınızda
Moonship**, bir bilgisayardaki hangi ajanların Moonship’i kullanabildiğini
gösterir; kullanamayan varsa yanında **Kur** durur. **MCP Sunucuları**,
bilgisayarlarınızın listelerindeki her sunucu için bir kart, her bilgisayar için
de bir anahtar gösterir: açınca sunucu oraya eklenip denenir, kapatınca oradan
kaldırılır. **Tümüne Ekle** onu eksik olan her bilgisayara ekler. Sunucunun gizli
anahtarı yalnızca o anda izin verirseniz birlikte gider, telefonda saklanmaz.

**Ayarlar**’da yazı tipi ve boyutu, renkler (Sistem, Açık, Koyu, OLED veya
içe aktarılan bir Ghostty ya da iTerm teması), tuş çubuğu, konuşarak yazma,
bildirimler, kilit ve Yenilikler bulunur. **Tuş Çubuğu** tuşları Terminal’de durdukları
gibi gösterir: bir tuşu çıkarın, başka birini ekleyin veya yerine sürükleyin;
katlanır bir telefonda menteşenin öbür yanına da geçer.

## Derleme ve yükleme

Xcode 27.2, iOS 27.1 çalışma ortamı, rustup, Go 1.27.5 ve Python 3 kurulu bir
Apple Silicon Mac kullanın. `prepare.sh` motoru, diyagramlarla formülleri çizen
kütüphaneyi (`draw/`; sabitlenmiş paketlerini Cargo bir kez indirir) ve
Tailscale ağına katılan kütüphaneyi (`tailnet/`; sabitlenmiş modüllerini Go bir
kez indirir) derler,
sabitlenmiş paketleri getirir ve projeyi `project.yml`’den üretir; dosya
ekleyip çıkardıktan sonra yeniden çalıştırın. `install.sh` derlemeyi Xcode’un
tanıdığı bir aygıta yükler.

```sh
mobile/Scripts/prepare.sh && open mobile/Moonship.xcodeproj
DEVELOPMENT_TEAM="$TEAM_ID" mobile/Scripts/install.sh "$PHONE_UDID"
```

## Doğrulama

Ayrı bir simülatör kullanın. Arayüz akışları localhost’ta kendi Moonship’i
olan geçici bir SSH sunucusuna karşı çalışır ve sonunda onu kapatır.
Komutlar [İngilizce rehberde](README.md#verification). Birim testleri
listeyi, adları ve ayarları masaüstünün kurallarına ve önceki sürümlerin
kaydettiği ayarlara göre denetler. Akışlar bir çalışma alanını açar,
kenardan kaydırarak geri döner, yeni iş başlatır, Değişiklikler’den commit
eder; Bildirimler’i, Görevler’i ve geniş bir ekranı ziyaret eder.
