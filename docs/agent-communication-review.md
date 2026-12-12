# Ajan iletişimi için kod incelemesi

Başlangıç sürümü [8b7f0bc](https://github.com/burakgon/moonship/tree/8b7f0bc4c39f26927b92837168cc3fd282207a42). İki bağımsız inceleme aynı çalışma ağacını ve yeni dosyaları kapsadı. Satır numaraları ilk inceleme sırasındaki koda ve [uygulama planına](agent-communication.md) aittir. Her bulgunun sonunda yapılan düzeltme yer alıyor. [Uçtan uca testler](../crates/moonship/tests/consultations/mod.rs) güncel davranışı gösteriyor.

## Standards

### Yazılı kurallar

1. **Yüksek.** `consult/console.rs:80` içinde `text.strip_prefix("/task ")` Ask seçiliyken bile yazılan veya yapıştırılan metne düzenleme yetkisi veriyordu. [Sözlük 87–89](../GLOSSARY.md) uyarınca Ask yalnızca danışma, Task tek turluk düzenleme iznidir. Metin öneki kaldırıldı. Kartta değişikliği yalnız açık mod seçimi yapar.
2. **Yüksek.** `core.rs:1878–1895` içindeki `book.current(id).or_else(|| book.latest(id))` doğrudan `inferred: false` döndürüyordu. Helper henüz OSC 7501 raporu göndermeden “working” görünebiliyordu. `judge()` OSC kayıtlarına baktığı için Sidebar ile Attention strip ayrışabiliyordu. [ADR 4](adr/0004-status-from-protocols-and-hooks-never-the-screen.md) ve sözlük 59–80 gereği artık `agent()` rapora veya açıkça işaretli tahmine dayanıyor. Kuyruk yalnızca Working açıklamasını zenginleştiriyor.
3. **Orta.** `core.rs:817–820` içindeki `.state.word()` yüzünden `agents --json` bir Helper için `status: "answered"` verirken `status` komutu `done` verebiliyordu. Sözlük 63–65 beş Status değeri tanımlar. İki komut aynı kaynağı kullanıyor. Turun `state` alanı soru, cevap ve geçmiş çıktılarında ayrı.

### Tasarım değerlendirmeleri

4. **Olası Divergent Change.** `app/rename_card.rs:40–61` ve `app/window.rs:3039–3055` içinde `Renaming::ask` ile ad değiştirme ve mesaj gönderme birleşmişti. `typed.lines().next()` yapıştırılan ilk sorunun kalanını sessizce atıyordu. Ortak alan çizimi korundu, ilk mesajın durumunu ve çok satırlı girişi `FirstMessage` ayırıyor.
5. **Olası Primitive Obsession.** `consult/mod.rs:41`, `consult/command.rs:53,119`, `core/conversations.rs:109` ve `consult/provider.rs:126` içinde `agent: String` hem program adı hem `@id` idi. Hedef artık girişte `Target::Program` veya `Target::Helper` olarak ayrıştırılıyor.
6. **Olası Mysterious Name.** `consult/mod.rs:127–129` içindeki `running()` hem Running hem Queued için doğru dönüyordu. Adı `pending()` oldu.
7. **Olası Duplicated Code.** `consult/mod.rs:206–218` içindeki `cancel` ve `ended` aynı döngüyü tekrarlıyordu. Son durum ve gerekçe tek bir `ended` işlemine geçiyor.

## Spec

### Kapsam dışı davranış

1. **Yüksek.** Satır 106, “Konuşma metninden yetki çıkarılmaz.” `consult/console.rs:80` Ask modunda bile `/task ` ile başlayan metni yazma yetkili göreve dönüştürüyordu. Yapıştırılan metin de bu yolu izliyordu. Önek kaldırıldı ve düz metin ile alıntıların yetki veremediği sınandı.

### Hatalı uygulama

2. **Yüksek.** Satır 94, “Yapıştırılan birden fazla satır kullanıcı gönderene kadar tek taslaktır.” `app/rename_card.rs:60–61` ilk mesajda yalnız ilk satırı saklıyordu. Görevin devamındaki sınırlar ve dosya adları kayboluyordu. Tüm satırlar korunuyor. `an_agent_message_keeps_all_the_lines_of_a_paste` bunu sınar.
3. **Orta.** Satır 92, “Return ile gönderir.” `app/window.rs:3040–3053,562–566` isteği kuyruğa ekler eklemez taslağı siliyordu. Core isteği reddederse hata görünmüyordu. İlk mesaj kabul yanıtını bekliyor. Ret halinde metin ve neden birlikte görünür.
4. **Orta.** Satır 95, “Hata halinde bekleyen düzenlemeler iptal edilir.” `consult/mod.rs:195–202` kuyruğu iptal ederken `consult/console.rs:88–91,161–163` yalnız sıraya girişi ve çalışan turun hatasını gösteriyordu. Artık kart iptal edilen turları numaralarıyla gösteriyor. Bu görevler sonraki isteğe eklenmiyor.

### Eksik doğrulama

5. Satır 71, “Her program için boş çıktı, geçersiz kayıt, başarısız çıkış, çok uzun yanıt ve kontrol karakterlerini sına.” Yalnız Pi’nin başarısız çıkışı denenmişti. Yeni testler dört programı da bu sınırlar için kapsıyor. Geçersiz JSON kayıtları olay veya JSON döndüren üç programda sınanıyor. Codex son cevabı düz metin olarak veriyor.
6. Satır 60, “İki eşzamanlı soru ters sırada bittiğinde odak, cevap, sahip ve görünür Helper eşleşmelerinin korunması.” `tests/consultations/mod.rs:109–134` tek Helper’da sıralı işleri sınıyordu. İki ayrı Helper’ın ters sırada bitişi artık `two_helpers_reply_in_reverse_order_without_stealing_focus_or_swapping_results` ile sınanıyor.

**Standards** toplam 7 bulgu içeriyordu, en ağırları örtük yazma izni ve raporsuz durum bildirimiydi. **Spec** toplam 6 bulgu içeriyordu, en ağırları örtük yazma izni ve çok satırlı mesaj kaybıydı. İki incelemedeki tüm bulgular ele alındı.
