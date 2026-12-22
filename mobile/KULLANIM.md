# iPhone ve iPad’de Moonship

Bilgisayarlarındaki bütün ajanları gör, bekleyeni yanıtla, neyi
değiştirdiğini oku, gönder ve sıradaki işi başlat. Uygulama Türkçe ve
İngilizce kullanılabilir.

[English guide](README.md)

<p>
<picture><source media="(prefers-color-scheme: dark)" srcset="Pictures/list-dark.png"><img src="Pictures/list-light.png" width="250" alt="İki bilgisayarın çalışma alanları, bir ajan bekliyor"></picture>
<picture><source media="(prefers-color-scheme: dark)" srcset="Pictures/workspace-dark.png"><img src="Pictures/workspace-light.png" width="250" alt="Sekmeleri, terminali ve tuş çubuğuyla bir çalışma alanı"></picture>
<picture><source media="(prefers-color-scheme: dark)" srcset="Pictures/changes-dark.png"><img src="Pictures/changes-light.png" width="250" alt="Sıradaki adımı söyleyen düğmeyle Değişiklikler"></picture>
</p>

## Bilgisayar bağla

Ajanlarının çalıştığı bilgisayarı ekle: Moonship kurulu bir Mac veya
Linux bilgisayar ya da SSH ile ulaştığın herhangi bir bilgisayar.

- **Kod Tara:** Kodu bilgisayarda Settings › Computers and Phones’daki
  **Connect a Phone…** gösterir. Mac’te izin vermeden önce iki aygıttaki
  altı haneyi karşılaştır.
- **Kod Gir:** Mac’te **Copy code** ile kopyaladığın kodu ya da bir dosyayı
  alır.
- **Yakındakini Bul:** Bu ağdaki ve Tailscale’deki bilgisayarları listeler.
- **Adres Gir:** SSH içindir; kullanıcı adı ve parola ya da anahtar ister. İlk
  bağlantıda anahtarın parmak izini bilgisayardakiyle karşılaştır. Çalışma
  alanları ve ajanlar için **Moonship**’i, düz bir oturum için SSH, tmux,
  Zellij veya Herdr’ı seç.

Kod önce incelemen için gösterilir: **Bağlan**’a basmadan hiçbir şey eklenmez,
hiçbir yere bağlanılmaz.

**Diğer → Bilgisayarlar**’daki **+**, aynı dört yolla yeni bir bilgisayar
ekler. Her satır bilgisayarın sayfasını açar: nasıl bağlı olduğu, adı ve
adresi, giriş, Moonship Direct, Tanılama, **Bağlantıyı Kes** ve
**Bilgisayarı Kaldır…**. Ulaşılamayan bir bilgisayarda **Neden
Bağlanamıyorum?** neyin denendiğini, neyin yanıt verdiğini ve bilgisayarda
neye bakacağını söyler.

## Mac’te Moonship Direct

Direct, Moonship’in Mac’e kendi bağlantısıdır: özel ağlarda veya
Tailscale’de UDP 47761. Eşleme telefona kabuğuna ve dosyalarına en çok 90
gün erişim verir; anahtar telefonda kalır. Bir telefonun erişimini Mac’te
Settings › Computers and Phones’daki **Revoke** kaldırır. Ekranlar Direct
ister.

## Liste

Tek ekran bütün bilgisayarların çalışma alanlarını tutar. Her bilgisayarın
başlığında bağlıyken yeşil bir nokta, değilse **Çevrimdışı** ve **Bağlan**
görünür.

Bir satırda projenin harfleri kendi renginde, çalışma alanının adı, dalı
veya projesi ve ajanın son söylediği yer alır. Sağda: çalışırken bir
halka, seni beklerken turuncu, bitip okunmadıysa yeşil bir onay, hata
verdiyse kırmızı. Bir ajanın açtığı Yardımcı onun altında durur.
Sabitlenen satırlar önce gelir. Arama alanı çalışma alanlarını, sekmeleri,
açık dosyaları ve bilgisayarları bulur. Uzun basınca Yeni sekme, Buradan
yeni çalışma alanı…, Yeniden adlandır…, Sabitle ve Sil… (klasörü bilgisayarda
kalacaksa Listeden kaldır…) çıkar.

## Ajanı yanıtla

Bekleyen satıra dokun: çalışma alanı o ajanın sekmesinde açılır, geri
düğmesi bekleyen diğerlerini sayar. Terminale yaz veya altındaki tuşları
kullan: önce Yapıştır, Dosya, Fotoğraf ve Yaz’ı açan **+**, sonra esc, tab,
ctrl, gerisi kaydırınca. ctrl’ye iki kez dokunmak onu kilitler. Oklar, hep
görünen tek bir tuştadır: istediğin yöne sürükle, uzağa çektikçe hızlanır;
kenarına dokun veya basılı tut; ortasına dokununca dört ok tuşların yerine
gelir. Yapıştırdığın birden çok satır, sen gönderene kadar orada bir alanda
bekler. Ajanlar arası bir konuşma (`moonship ask`) okunup yanıtlanan bir
sekmedir.

Sekmeler üstte dizilir. Sondaki **+** bir menü açar: o bilgisayarda kurulu
ajanlar, her birinin planında kalan, terminal ve tarayıcı. Bir ajana
dokununca ayarlandığı gibi başlar. **Seçeneklerle Aç…** önce tek bir
sayfada sorar: ajan, o başlatma için modeli ve eforu, sohbet mi terminal
mi, bir de planında kalan; telefon seçtiğin biçimi hatırlar. **Konuşmayı
Sürdür…** o bilgisayardaki ajanların sakladığı konuşmaları, önce bu
projeninkileri, üstünde bir aramayla listeler: dokununca konuşma, ajan
yapabiliyorsa sohbet olarak sürer; uzun basınca terminalde açılır. **…**
içinde Bul, Dosyalar, Tarayıcı, Ekranlar, Tam ekran, Sekmenin adını
değiştir… ve Sekmeyi kapat bulunur. Kapatmak yalnızca bir program
kaybolacaksa sorar ve **Geri al** sekmeyi geri getirir.

## Sohbet

Sohbet olarak çalışan bir ajan telefonda terminal istemez: yanıtları
metindir, yaptıkları dokununca açılan kısa satırlardır. Bir şey sorduğunda
kart komutun veya değişikliğin tamamını gösterir; **İzin Ver**, sonunu
gördükten sonra çalışır. Alana yaz, **+** ile fotoğraf ve dosya gönder,
iletiyi sırada beklet veya ajanı durdur. Bağlantı yokken yazdığın
telefonda bekler ve bir kez gönderilir. Bilgisayar, masaüstü penceresi ve
telefon aynı konuşmayı gösterir; ilk verilen yanıt geçerlidir.

Yeni çalışma alanı Claude Code’u sohbet olarak başlatır. Terminalini
istersen ajanın menüsünden **Terminal**’i seç, telefon bunu hatırlar.
Sekmelerin **+** düğmesinde bunu **Seçeneklerle Aç…** sorar. Claude Code
sekmesinin üstündeki düğme aynı konuşmayı diğer biçiminde sürdürür,
kabukta elle açtığında da. Ajan çalışıyorsa önce sorar.

## Yeni iş başlat

Listedeki **+** henüz başlamamış bir konuşma açar. Başlığı projedir:
dokununca başka birini seçer veya bir klasör açarsın. Ne yapılacağını yaz
ve gönder. Alanın üstünde ajan (hesapları, modeli ve eforuyla, sohbet veya
terminal olarak) ve nerede başlayacağı durur: main’den yeni bir dal, başka
bir daldan yeni bir dal veya projenin klasörü. Bu projede son başlatılan
ajan seçili gelir. Üstte projenin son konuşmaları vardır; yeni iş yerine
birini sürdürebilirsin. Gönderdiğin, çalışma alanı hazır olana kadar orada
durur, sonra uygulama içine geçer; sayfadan çıkarsan listedeki satırı
Başlatılıyor… der. Başlamayan bir iş yazdığın her şeyi nedeniyle geri
verir, satırına dokununca da. Göndermediğin, yazdığın projede seni bekler;
başlıktan başka bir proje seçersen onunla gider. Görev desteği olmayan bir
bilgisayarda alan çalışma alanının adını alır.

## İncele ve gönder

**Değişiklikler**, oturumun **…** menüsünden onun üzerine açılır: dal ve
başlangıcı, pull request, değişen dosyalar ve dalın commit’leri. Alttaki
tek düğme sıradaki adımı söyler; diğer adımlar sayfanın kendi **…**
menüsündedir. Farkını görmek için bir dosyaya, dosyalarını görmek için bir
commit’e dokun. Farkta bir satıra dokunup not yaz; **2 Notu Ajana Gönder**
notları ajana verir.

- **4 Dosyayı Commit Et…** mesajı altta açar; bilgisayarın önerdiği mesaj
  seçili gelir. Dosyaların yanındaki işaretler hangilerini alacağını
  söyler. Yarım bıraktığın mesaj, döndüğünde yerindedir.
- **2 Commit’i Gönder** hemen gönderir; yalnızca kancalar çalışacaksa önce
  sorar.
- **Pull Request Aç…** başlık, metin ve taslak seçeneğini sorar ve hangi
  dala gideceğini gösterir. Pull request’in kendi sayfası vardır:
  denetimleri, yanıt bekleyen yorumlar, dosyaları, commit’leri ve
  birleştirilebildiğinde **Birleştir…**
- **Birleştirmeyi Sürdür** çakışan dosya kalmayınca gelir. Her birini kendi
  satırında çöz ya da hepsini bir ajana ver.
- **Çalışma Alanını Sil…** önce neyin kalıcı olarak kaybolacağını, sonra
  orada hâlâ neyin çalıştığını, sonra neyin gidip neyin kaldığını söyler.

## Tarayıcı ve Ekranlar

Tarayıcıda sayfa bütün ekranı kullanır, adres altta durur. iPhone’da her
şey o tek satırdadır: kapat, geri ve ileri, adres ve **…**. Duo’da Kapat,
**…**, geri ve ileri yan sütunda durur.

Başka bir adres ya da bilgisayardaki bir portu yazmak için adrese dokunun.
Yazarken liste açık sayfaları ve bilgisayarda çalışan sunucuları gösterir.
Aynı sunucudaki başka bir yol öndeki sayfada açılır; başka her adres, açık
olanların yanında kendi sayfasında açılır. Bir sayfayı kapatmak için
satırını kaydırın. Moonship bir sunucuya tünel açmadan önce sorar.

**…** menüsünde Yenile, Sayfada Bul ve Masaüstü Sitesi, sonra Paylaş… ve
**İşaretle ve Ajana Gönder**, en sonda Sayfayı Kapat vardır. Bir sayfa
yüklenemediğinde ya da tüneli sona erdiğinde adresin üstündeki tek satır
bunu ve geri dönüş yolunu söyler. Bir sayfanın kendi sorduğu şey, başlığında
sayfanın adresiyle, sistemin sorusu olarak gelir.

### Bilgisayarları ve sunucuları bul

**Yakındakini Bul** bu ağdaki ve Tailscale’deki bilgisayarları listeler.
Tarayıcı, bilgisayarda çalışan geliştirme sunucularını gösterir; birini
açmak onu bir tünelle telefona getirir. Satırını kaydırınca çıkan
**Tüneli Kapat** bunu bitirir ve sayfalarını kapatır.

**Ekranlar** (**…** içinde) bilgisayarın ekranlarını, pencerelerini,
tarayıcı sayfalarını ve simülatörlerini listeler; her biri Direct
üzerinden canlı görünür.

**Denetimi Al** ile dokunuş tıklama, basılı tutulan parmak sağ tık,
gezdirilen parmak kaydırma olur. Satırın ilk düğmesi bunu sürüklemeye ya da
görüntünün altındaki bir izleme dörtgenine çevirir; ötekiler Mac’in
tuşları, metin alanı ve denetimin sonudur. Mac’i aynı anda tek aygıt
denetler: denetimi en son alan. Denetim, görüntü kesilince ve uygulamadan
çıkınca biter; Mac’te hiçbir şey basılı kalmaz.

## Geniş ekranlar ve klavye

iPad’de veya açık bir katlanır telefonda liste solda kalır, sekmeler ve
terminal tek bir kartta durur. Geniş bir iPad’de **Değişiklikler |
Dosyalar** sağdadır ve panel düğmesiyle gizlenir; diğerlerinde listenin
yanında, terminalin yerine açılır. Kitap duruşunda her yarı menteşenin
kendi tarafında kalır. Klavyeyle: ⌘N yeni çalışma alanı, ⌘T yeni sekme, ⌘W sekmeyi
kapat, ⌘P ara, ⌘J sıradaki bekleyen ajan, ⌘F bul, ⌘1–9 ve ⇧⌘[ ⇧⌘]
sekmeler, ⌥⌘G Değişiklikler, ⇧⌘C kopyalama modu.

## Diğer

**Diğer** bütün çalışma alanlarının pull request’lerini; projeleri (bir
klasör açılır, adı değişir veya listeden kaldırılır, dosyaları kalır);
bilgisayarları; kullanımı ve **Ayarlar**’ı tutar: yazı tipi ve boyutu,
renkler (Sistem, Açık, Koyu, OLED veya içe aktarılan bir Ghostty ya da
iTerm teması), tuş çubuğu, ajan bildirimleri, kilit, Yenilikler ve açık
kaynak lisansları.

**Tuş Çubuğu** tuşları Terminal’de durdukları gibi gösterir. Bir tuşu
çıkar, başka birini ekle veya yerine sürükle; katlanan bir telefonda
menteşenin öbür yanına da geçer.

**Kullanım** her planda kalanı gösterir: her sınırın çubuğu, eşit bir
hızın nerede duracağını gösteren bir çizgi ve sınırın ne zaman
yenileneceği.

## Derle ve yükle

Xcode 27.2, iOS 27.1 çalışma ortamı, rustup ve Python 3 kurulu bir Apple
Silicon Mac kullan. `prepare.sh` motoru derler, sabitlenmiş paketleri
getirir ve projeyi `project.yml`’den üretir; dosya ekleyip çıkardıktan
sonra yeniden çalıştır. `install.sh` derlemeyi eşlenmiş bir cihaza yükler.

```sh
mobile/Scripts/prepare.sh && open mobile/Moonship.xcodeproj
DEVELOPMENT_TEAM="$TEAM_ID" mobile/Scripts/install.sh "$PHONE_UDID"
```

## Doğrulama

Ayrı bir simülatör kullan. Arayüz akışları localhost’ta kendi Moonship’i
olan geçici bir SSH sunucusuna karşı çalışır ve sonunda onu kapatır.
Komutlar [İngilizce rehberde](README.md#verification). Birim testleri
listeyi, adları ve ayarları masaüstünün kurallarına ve önceki sürümlerin
kaydettiği ayarlara göre denetler. Akışlar bir çalışma alanını açar,
kenardan kaydırarak geri döner, çalışma alanı başlatır, Değişiklikler’den
commit eder, Bilgisayarlar’ı, Ayarlar’ı ve geniş ekranı ziyaret eder.
