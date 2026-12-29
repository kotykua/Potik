<p align="center">
  <img src="packaging/io.github.kotykua.Potik.png" alt="Логотип Potik" width="140"/>
</p>

<h1 align="center">Potik · Потік</h1>

<p align="center">
  <b>Швидкий та охайний менеджер завантажень для Linux</b><br/>
  GTK 4.10+ / libadwaita · Rust · рушій aria2
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache%202.0-blue?style=flat-square" alt="Ліцензія Apache 2.0"/></a>
  <img src="https://img.shields.io/badge/Rust-1.92%2B-dea584?style=flat-square&logo=rust&logoColor=white" alt="Rust"/>
  <img src="https://img.shields.io/badge/GTK-4.10%2B-4a86cf?style=flat-square&logo=gtk&logoColor=white" alt="GTK 4.10+"/>
  <img src="https://img.shields.io/badge/libadwaita-1.5%2B-3584e4?style=flat-square&logo=gnome&logoColor=white" alt="libadwaita"/>
  <img src="https://img.shields.io/badge/platform-Linux-fcc624?style=flat-square&logo=linux&logoColor=black" alt="Linux"/>
  <a href="https://github.com/kotykua/Potik/issues"><img src="https://img.shields.io/badge/PRs-welcome-brightgreen?style=flat-square" alt="PRs welcome"/></a>
  <a href="https://sonarcloud.io/summary/new_code?id=kotykua_Potik"><img src="https://sonarcloud.io/api/project_badges/measure?project=kotykua_Potik&metric=sqale_rating" alt="Maintainability Rating"/></a>
</p>

<p align="center">
  <a href="#можливості">Можливості</a> ·
  <a href="#встановлення">Встановлення</a> ·
  <a href="#використання">Використання</a> ·
  <a href="#як-це-працює">Як це працює</a> ·
  <a href="#безпека">Безпека</a> ·
  <a href="#ліцензія">Ліцензія</a>
</p>

---

**Potik** (укр. *«Потік»*) - легкий графічний менеджер завантажень із нативним інтерфейсом
GTK 4 / libadwaita та рушієм [aria2](https://aria2.github.io/). Багатоз'єднаннєві завантаження,
дзеркала, докачування, перевірка SHA-256 і підписів GPG - усе в охайному адаптивному вікні.
Інтерфейс повністю українською.

> Ідентифікатор застосунку: `io.github.kotykua.Potik`

<!-- Коли буде готовий знімок екрана, додайте його сюди:
<p align="center"><img src="packaging/screenshot.png" alt="Знімок екрана Potik" width="820"/></p>
-->

## Можливості

**Завантаження**
- ⚡ До **32 з'єднань** на файл (до 16 на один сервер) - сегментоване завантаження через aria2.
- 🪞 **Дзеркала** того самого файлу: додаткові URL пришвидшують завантаження понад ліміт одного сервера.
- ⏸️ Пауза, продовження, повторна спроба; до **3 активних завдань** одночасно, решта - у черзі.
- 🐢 Ліміт швидкості для кожного завдання (КіБ/с, `0` - без обмежень).
- ♻️ **Докачування наявних часткових файлів** із перевіркою їхньої цілісності перед стартом.

**Мережа**
- 🔐 HTTP Basic-авторизація в окремих полях - облікові дані не «зашиті» в посилання.
- 🎭 Власні `User-Agent` і `Referer` для кожного завантаження.
- 🧭 Автоматична перевірка посилання перед додаванням: підтримка `Range` (докачування)
  та попередження, якщо це схоже на HTML-сторінку, а не прямий файл.
- 📡 Стан «Очікування з'єднання» при зникненні мережі - без хибних швидкостей і прогресу.

**Цілісність файлів**
- #️⃣ Перевірка **SHA-256** після завершення завантаження.
- ✍️ Перевірка відокремленого підпису **GPG/PGP** із показом відбитка ключа.
  Ключі шукаються лише у локальній зв'язці - без автоматичного завантаження з мережі.

**Надійність**
- 💾 Черга переживає перезапуск застосунку: метадані та сесія aria2 зберігаються атомарно.
- 🧷 Контрольні точки карти шматків `.aria2` кожні ~2 секунди з `fsync` -
  навіть після аварійного завершення докачування не починається з нуля.
- 🧩 Автоматичне відновлення завдань, які aria2 встигла зберегти раніше за застосунок.

**Інтерфейс**
- 🎨 Нативний GTK 4 + libadwaita, адаптивне компонування для вузьких вікон.
- 🗂️ Фільтри з лічильниками: *Усі · Активні · Черга · Завершені · Помилки*.
- ⌨️ <kbd>Ctrl</kbd>+<kbd>N</kbd> - нове завантаження; вставлення URL з буфера одним кліком.
- 📂 Відкриття готового файлу або показ у папці прямо зі списку.

## Встановлення

### Залежності

Під час роботи потрібна команда `aria2c` (пакунок `aria2`), а для перевірки підписів - `gpg`
(необов'язково). Для збірки: Rust **1.92+**, GTK **4.10+** та свіжі GTK 4 / libadwaita з пакунків дистрибутива.

**Arch Linux / Manjaro**
```bash
sudo pacman -S --needed aria2 gtk4 libadwaita glib2-devel rust
sudo pacman -S --needed gnupg        # необов'язково, для підписів GPG/PGP
```

**Fedora**
```bash
sudo dnf install aria2 gtk4-devel libadwaita-devel glib2-devel cargo
sudo dnf install gnupg2              # необов'язково
```

**Debian / Ubuntu**
```bash
sudo apt install aria2 libgtk-4-dev libadwaita-1-dev libglib2.0-dev-bin cargo
sudo apt install gnupg               # необов'язково
```

> 💡 Потік використовує нові API GTK/libadwaita, тож на LTS-дистрибутивах пакунки
> можуть бути застарими - краще брати свіжі версії (Arch, Fedora тощо).

### Збірка з коду

```bash
git clone https://github.com/kotykua/Potik.git
cd Potik
cargo build --release
cargo run --release
```

Готовий виконуваний файл з'явиться в `target/release/`.

## Використання

1. Натисніть **«Додати URL»** (або <kbd>Ctrl</kbd>+<kbd>N</kbd>) і вставте посилання.
   Потік одразу перевірить, чи підтримує сервер докачування, і попередить про непряме посилання.
2. За потреби вкажіть назву файлу, папку, кількість з'єднань і ліміт швидкості.
3. Розгорніть **«Параметри з'єднання»**, щоб додати дзеркала, `User-Agent`, `Referer`
   або дані HTTP-авторизації.
4. Розгорніть **«Перевірка файлу»**, щоб задати SHA-256 або файл підпису `.sig`/`.asc`.
5. Маєте частковий файл? Увімкніть **«Докачати наявний файл»** і вкажіть його точну назву -
   Потік перевірить файл і продовжить із місця зупинки.
6. Керуйте завданнями зі списку: пауза, продовження, повтор, відкриття файлу чи папки.

Типову папку, кількість з'єднань і ліміт швидкості можна задати в **Налаштуваннях**.

## Як це працює

Інтерфейс ніколи не блокується: уся робота з мережею та диском відбувається у воркері,
а UI обмінюється з ним повідомленнями через канали.

```text
┌────────────────┐   mpsc    ┌────────────────┐  JSON-RPC  ┌────────────────┐
│       UI       │ ◄───────► │     engine     │ ◄────────► │     aria2c     │
│ GTK4/libadwaita│           │ (воркер-потік) │            │   127.0.0.1    │
└────────────────┘           └───────┬────────┘            └────────────────┘
                                     │
                    ┌────────────────┼────────────────┐
                    ▼                ▼                ▼
             downloads.json    checkpoints/     SHA-256 · GPG
             queue.session     (кожні ~2 с)    (фоновий потік)
```

| Модуль | Призначення |
|---|---|
| `src/aria.rs` | Запуск і керування `aria2c`, клієнт JSON-RPC |
| `src/engine.rs` | Черга завантажень, життєвий цикл завдань, синхронізація стану |
| `src/checkpoint.rs` | Атомарний запис, контрольні точки `.aria2`, `fsync` |
| `src/probe.rs` | Перевірка посилань: `Range`, тип вмісту, HTTP-параметри |
| `src/verification.rs` | SHA-256 (ring) і перевірка підписів GPG |
| `src/process.rs` | Анонімні файли (memfd), завершення дочірніх процесів, випадкові значення |
| `src/settings.rs` | Налаштування застосунку |
| `src/ui.rs`, `src/ui/dialogs.rs` | Інтерфейс та діалоги GTK 4 / libadwaita |

**Де зберігаються дані**

| Шлях | Вміст |
|---|---|
| `~/.local/share/potik/downloads.json` | Черга та метадані завдань |
| `~/.local/share/potik/queue.session` | Сесія aria2 (очищена від облікових даних) |
| `~/.local/share/potik/checkpoints/` | Копії контрольних файлів `.aria2` |
| `~/.config/potik/settings.json` | Налаштування |

## Безпека

Потік проєктувався так, щоб секрети не витікали ні в `ps`, ні на диск:

- 🔒 RPC aria2 слухає **лише `127.0.0.1`** на випадковому порту з випадковим токеном.
- 🎫 Токен передається через анонімний файл у пам'яті (`memfd`) - не в аргументах процесу.
- 🧠 Логін і пароль живуть лише в оперативній пам'яті; «сира» сесія з секретами -
  у tmpfs (`/dev/shm`), а на диск потрапляє лише очищена версія.
- 🗄️ Файли стану створюються з правами `0600`, теки - `0700`; записи атомарні, з `fsync`.
- 👶 `aria2c` автоматично завершується разом із застосунком (`PR_SET_PDEATHSIG`) -
  жодних осиротілих процесів.
- 🚫 Лише HTTP/HTTPS: торенти, metalink і DHT вимкнені.
- 1️⃣ Один екземпляр на чергу завдяки блокуванню `instance.lock`.

## Внесок

Відкриті [issue](https://github.com/kotykua/Potik/issues) та pull request-и вітаються!
Перед надсиланням, будь ласка, перевірте код:

```bash
cargo fmt --all
cargo clippy --all-targets
```

## Ліцензія

Поширюється за умовами **Apache License, Version 2.0** - див. файл [LICENSE](LICENSE)
або [текст ліцензії](https://www.apache.org/licenses/LICENSE-2.0).

---

<p align="center">
  <sub>Створено з ❤️ на Rust · <a href="https://github.com/kotykua/Potik">github.com/kotykua/Potik</a></sub>
</p>
