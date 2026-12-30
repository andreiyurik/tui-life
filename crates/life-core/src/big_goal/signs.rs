use crate::text::with_capital;

pub const SIGNS: [&str; 30] = [
    "flag",
    "motorcycle",
    "bicycle",
    "car",
    "plane",
    "globe",
    "sail",
    "bag",
    "gold",
    "diamond",
    "crown",
    "briefcase",
    "rocket",
    "chart",
    "shop",
    "laptop",
    "play",
    "house",
    "key",
    "family",
    "tree",
    "race",
    "dumbbell",
    "trophy",
    "heart",
    "speech",
    "diploma",
    "book",
    "note",
    "camera",
];
const PLAIN: &str = SIGNS[0];
const COUNTED_IN_MONEY: &str = "bag";
const NAMED: [(&str, &str); 6] = [
    ("play", "Video"),
    ("speech", "Language"),
    ("note", "Music"),
    ("sail", "Sailing"),
    ("bag", "Money bag"),
    ("gold", "Gold bars"),
];

struct Words {
    sign: &'static str,
    sure: &'static str,
    weak: &'static str,
}

const fn words(sign: &'static str, sure: &'static str, weak: &'static str) -> Words {
    Words { sign, sure, weak }
}

const WORDS: [Words; 29] = [
    words(
        "motorcycle",
        "motorcycle* motorbike* motorcycling moto harley ducati мото мотоцикл* мотопутешеств* мотопробег* байк байке байка",
        "",
    ),
    words(
        "bicycle",
        "bicycle* bike bikes cycling cyclist велосипед* велопробег* велопоход* велопутешеств* велик велике",
        "",
    ),
    words("car", "car cars tesla porsche bmw автомобил* машину машина машины авто тачку", "водить drive"),
    words(
        "plane",
        "airplane* aeroplane* aircraft pilot pilots flying самолет* пилот пилота пилотом летать",
        "fly улететь полететь flight flights",
    ),
    words(
        "globe",
        "world countries globe travel travels traveling travelling мир мира миру страны стран путешеств* кругосвет*",
        "trip ride проехать поехать объехать объездить japan iceland япони* исланди* country",
    ),
    words(
        "sail",
        "sail sails sailing yacht* boat boats regatta яхт* парус паруса парусник* парусн* лодк* регат*",
        "sea ocean море моря океан*",
    ),
    words(
        "bag",
        "savings million millionaire millions invest investing investments pension debt debts income накопи* накопления сбережени* миллион* капитал* инвест* пенси* долг долги долгов доход дохода",
        "save money earn wealth деньги денег заработать зарабатывать отложить скопить",
    ),
    words("gold", "gold bullion золото золота золотые слиток слитки слитков", ""),
    words("diamond", "diamond* jewel jewels jewelry jewellery бриллиант* алмаз* драгоценн* ювелир*", ""),
    words("crown", "crown leader king queen корона корону лидер лидером король", "best лучший лучшим первым"),
    words(
        "briefcase",
        "business businesses company companies clients client agency career promotion бизнес бизнеса бизнесы бизнесом компани* клиент* карьер* агентств* фирма фирму",
        "job work работа работу работы",
    ),
    words(
        "rocket",
        "startup startups app apps product products saas launch стартап* приложени* продукт продукта продукты запустить",
        "project проект",
    ),
    words(
        "chart",
        "revenue sales profit turnover growth mrr arr выручк* прибыл* продаж* оборот оборота",
        "grow double вырасти удвоить",
    ),
    words(
        "shop",
        "shop shops store stores cafe restaurant bakery магазин* кафе ресторан* кофейн* пекарн*",
        "",
    ),
    words(
        "laptop",
        "code coding programming programmer developer software website websites программир* программист* разработчик* сайт сайта сайты",
        "rust python remote удаленн* удаленк*",
    ),
    words(
        "play",
        "youtube video videos vlog channel subscriber* tiktok ютуб* ютюб* канал канала каналы подписчик* видео видеоблог* блог блога блогер*",
        "film movie фильм фильма",
    ),
    words(
        "house",
        "house houses home apartment* mortgage cottage дом дома домик квартир* ипотек* коттедж* дача дачу дачи",
        "flat move renovation ремонт переехать",
    ),
    words("key", "rent landlord keys key ключ ключи аренд* снять", "own"),
    words(
        "family",
        "family wedding marry child children kids parents baby семья семью семьи семье свадьб* жениться замуж ребенок ребенка дети детей родител*",
        "son daughter сын сына дочь дочери",
    ),
    words(
        "tree",
        "tree trees garden orchard forest farm сад сада дерево дерева деревья деревьев лес леса ферма ферму",
        "nature природ*",
    ),
    words(
        "race",
        "marathon* triathlon* ironman race races марафон* полумарафон* триатлон* забег*",
        "run running km пробежать бегать бег",
    ),
    words(
        "dumbbell",
        "gym muscle muscles bench deadlift squat pushups pullups powerlifting спортзал* мышц* штанг* гантел* жим подтянуться подтягиван* отжаться отжиман*",
        "strong lift strength kg сильным поднять кг",
    ),
    words(
        "trophy",
        "champion champions championship tournament medal win чемпион* турнир* медал* соревнован* победить выиграть",
        "award prize приз премию",
    ),
    words(
        "heart",
        "health healthy smoking heart love doctor здоров* курить сердце сердца любовь",
        "sleep weight похудеть сон вес",
    ),
    words(
        "speech",
        "language languages spanish english german french italian japanese chinese portuguese fluent язык языка языке языки испанск* английск* немецк* французск* итальянск* японский японского китайск* португальск*",
        "speak speaking говорить заговорить",
    ),
    words(
        "diploma",
        "degree university diploma exam exams mba phd college диплом* университет* экзамен* институт* магистратур* аспирантур*",
        "study learn course учиться выучить курс курсы",
    ),
    words(
        "book",
        "book books novel novels bestseller книга книгу книги книг роман романа бестселлер*",
        "write read reading написать прочитать прочесть читать",
    ),
    words(
        "note",
        "song songs album albums piano guitar music singer violin drums песн* песен альбом* гитар* пианино фортепиано музык* скрипк*",
        "sing concert петь спеть концерт",
    ),
    words(
        "camera",
        "photo photos photographer photography exhibition camera фото фотограф* фотограф фотосесси* выставк* камера камеру",
        "shoot снимать",
    ),
];

fn holds(known: &str, word: &str) -> bool {
    known.split(' ').any(|known| match known.strip_suffix('*') {
        Some(beginning) => word.starts_with(beginning),
        None => word == known,
    })
}

pub fn sign_for(title: &str, is_counted_in_money: bool) -> &'static str {
    let title = title.to_lowercase().replace('ё', "е");
    let all = || title.split(|letter: char| !letter.is_alphanumeric()).filter(|word| !word.is_empty());
    let first = |words_of: fn(&Words) -> &'static str| {
        all().find_map(|word| WORDS.iter().find(|words| holds(words_of(words), word)))
    };
    let sure = first(|words| words.sure).map(|words| words.sign);
    sure.or(is_counted_in_money.then_some(COUNTED_IN_MONEY))
        .or_else(|| first(|words| words.weak).map(|words| words.sign))
        .unwrap_or(PLAIN)
}

pub fn name_of_sign(sign: &str) -> String {
    let own = NAMED.iter().find(|(known, _)| *known == sign);
    own.map_or_else(|| with_capital(sign), |(_, name)| (*name).to_owned())
}
