import type { Action, Phase } from './types';

export const LANGUAGES = { en: 'English', id: 'Indonesia' } as const;
export type Language = keyof typeof LANGUAGES;

type Says = { title: string; text: string };

interface Texts {
	login: {
		title: string;
		text: string;
		code: string;
		open: string;
		wrong: string;
		many: string;
		lost: string;
		forgot: string;
	};
	menu: { name: string; overview: string; stake: string; week: string; server: string; settings: string };
	settings: { black: string; dim: string; light: string; system: string; help: string; guide: string; scan: string; source: string; codeText: string };
	logout: string;
	theme: string;
	language: string;
	lost: string;
	stillOpen: string;
	connecting: string;
	phase: Record<Phase, Says>;
	syncing: (height: string) => Says;
	soon: Says;
	noWallet: Says;
	alone: Says;
	outdated: Says;
	next: (when: string) => string;
	nextBlock: string;
	block: (height: string, ago: string) => string;
	peers: (n: number) => string;
	setup: {
		fund: string;
		fundText: (needed: string, stake: string, fee: string) => string;
		has: (balance: string, missing: string) => string;
		enough: (balance: string) => string;
		register: string;
		registerText: string;
		copy: string;
		copyText: string;
		copied: string;
		faucet: string;
	};
	week: {
		title: string;
		uptime: (day: string, week: string, month: string) => string;
		seen: string;
		missed: string;
		before: string;
		open: string;
		waiting: string;
		day: string;
		sevenDays: string;
		month: string;
		missedTitle: string;
		noneMissed: string;
		why: string;
	};
	stake: {
		title: string;
		all: string;
		own: string;
		others: string;
		daily: string;
		dailyNote: string;
		apr: string;
		votes: string;
		commission: string;
		wallet: string;
		add: string;
		withdraw: string;
		returning: string;
		nothing: (days: number) => string;
		ready: string;
		readyAt: (when: string) => string;
		claim: string;
	};
	server: {
		title: string;
		cpu: string;
		cores: (n: number) => string;
		memory: string;
		disk: string;
		of: (used: string, total: string) => string;
		node: string;
		up: (time: string) => string;
		on: string;
		version: string;
		block: string;
		nodes: string;
		now: string;
		history: string;
		restart: string;
		messages: string;
		update: (version: string) => string;
		updateText: string;
	};
	finger: {
		title: string;
		login: string;
		useCode: string;
		useFinger: string;
		about: string;
		none: string;
		add: string;
		remove: string;
		since: (date: string) => string;
		needsName: string;
		canceled: string;
		wrong: string;
	};
	action: Record<Action['kind'], { title: string; button: string; text: (days: number) => string }>;
	amount: string;
	commission: string;
	commissionNote: string;
	available: (amount: string) => string;
	all: string;
	notAmount: string;
	tooLittle: (amount: string) => string;
	tooMuch: string;
	belowMinimum: (amount: string) => string;
	fee: string;
	registrationFee: string;
	total: string;
	comesBack: string;
	review: string;
	back: string;
	cancel: string;
	refused: string;
	dearer: string;
	last: Record<'waiting' | 'done' | 'failed', string>;
	sec: (n: number) => string;
	min: (n: number) => string;
	hour: (n: number) => string;
	day: (n: number) => string;
	ago: (time: string) => string;
}

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`;

const en: Texts = {
	login: {
		title: 'Your validator',
		text: 'Type the login code that the installer has shown.',
		code: 'Login code',
		open: 'Log in',
		wrong: 'This code is wrong. Compare it with the one from the server.',
		many: 'Too many wrong codes. Wait a minute, then try again.',
		lost: 'The server does not answer.',
		forgot: 'Lost the code? Make a new one on the server:'
	},
	menu: { name: 'Menu', overview: 'Overview', stake: 'Stake', week: 'Check-ins', server: 'Server', settings: 'Settings' },
	settings: {
		black: 'Dark',
		dim: 'Dim',
		light: 'Light',
		system: 'Automatic',
		help: 'Help and more',
		guide: 'Guide for validators',
		scan: 'This validator on KisiScan',
		source: 'Source code',
		codeText: 'Lost the login code, or somebody else has seen it? A new one ends all logins. Run this on the server:'
	},
	logout: 'Log out',
	theme: 'Appearance',
	language: 'Language',
	lost: 'The server does not answer. What you see may be old.',
	stillOpen: 'You are still logged in, because the server did not answer. Try to log out again.',
	connecting: 'Connecting…',
	phase: {
		none: {
			title: 'Not a validator yet',
			text: 'This server follows the network. Register to vote on blocks and to earn rewards.'
		},
		idle: {
			title: 'Not elected',
			text: 'This validator does not vote. The hourly election takes the 16 with the most stake, and each needs the minimum.'
		},
		waits: {
			title: 'Waiting for the election',
			text: 'Checked in. It votes as soon as it is elected.'
		},
		listening: {
			title: 'Listening first',
			text: 'Elected. For up to an hour and a half it makes sure that no other machine votes with this wallet.'
		},
		votes: { title: 'Voting on every block', text: 'Everything runs as it should. You do not have to do anything.' },
		leaving: {
			title: 'Leaving the network',
			text: 'It still votes until the others can do without it. Leave the server on for now.'
		},
		stopped: {
			title: 'Stopped',
			text: 'Nobody waits for this validator, so the server can be turned off. The stake stays where it is, without rewards.'
		},
		sameKey: {
			title: 'Another machine uses this wallet',
			text: 'This one has stopped, or you would lose 5% of the stake. Turn the other one off, then restart: sudo systemctl restart kisinode'
		},
		banned: {
			title: 'Banned',
			text: 'This validator has voted for two different blocks. It can never vote again. You can withdraw the rest of the stake.'
		}
	},
	syncing: (height) => ({
		title: 'Catching up',
		text: `The server loads the blocks it has missed. It has ${height} so far.`
	}),
	soon: {
		title: 'Registered',
		text: 'It checks in by itself once per hour, and votes from the election after that. The 16 validators with the most stake are elected.'
	},
	noWallet: { title: 'No wallet', text: 'This node only follows the network. Start it with --wallet to run a validator.' },
	alone: { title: 'No connection', text: 'No other node answers. Check the internet connection of the server.' },
	outdated: {
		title: 'This program is too old',
		text: 'The network follows new rules that it does not know. Update it now, it cannot vote until then.'
	},
	next: (when) => `Next election in ${when}`,
	nextBlock: 'The next election comes with the next block',
	block: (height, ago) => `Block ${height}, ${ago}`,
	peers: (n) => `${plural(n, 'node')} connected`,
	setup: {
		fund: 'Send KISI to this server',
		fundText: (needed, stake, fee) =>
			`At least ${needed} KISI and a little for gas: ${stake} are your stake and stay yours, ${fee} are the price of registering.`,
		has: (balance, missing) => `It has ${balance} KISI. ${missing} are missing.`,
		enough: (balance) => `It has ${balance} KISI. That is enough.`,
		register: 'Register as a validator',
		registerText: 'You choose your stake and your commission. It takes part after about one or two hours.',
		copy: 'Copy address',
		copyText: 'Copy',
		copied: 'Copied',
		faucet: 'Faucet, 10 KISI per day'
	},
	week: {
		title: 'Check-ins of the last 7 days',
		uptime: (day, week, month) => `${day} in 24 hours, ${week} in 7 days, ${month} in 30 days`,
		seen: 'checked in',
		missed: 'missed',
		before: 'not a validator yet',
		open: 'still possible',
		waiting: 'One cell per hour, filled by KisiScan after the first check-in.',
		day: '24 hours',
		sevenDays: '7 days',
		month: '30 days',
		missedTitle: 'Missed hours',
		noneMissed: 'None in the last 7 days.',
		why: 'A validator that misses a check-in cannot vote in the next hour, and gets no reward for it. Usually the server was off or had no connection.'
	},
	stake: {
		title: 'Stake',
		all: 'At this validator',
		own: 'Yours',
		others: 'From others',
		daily: 'Reward per day',
		dailyNote: 'about, for your part',
		apr: 'For delegators per year',
		votes: 'Share of the votes',
		commission: 'Commission',
		wallet: 'Free in the wallet',
		add: 'Add stake',
		withdraw: 'Withdraw',
		returning: 'On its way back',
		nothing: (days) => `Nothing. Stake that you withdraw waits here for about ${plural(days, 'day')}.`,
		ready: 'ready',
		readyAt: (when) => `in ${when}`,
		claim: 'Claim to the wallet'
	},
	server: {
		title: 'Server',
		cpu: 'Processor',
		cores: (n) => plural(n, 'core'),
		memory: 'Memory',
		disk: 'Disk',
		of: (used, total) => `${used} of ${total}`,
		node: 'Kisinode',
		up: (time) => `server on for ${time}`,
		on: 'Server on for',
		version: 'Version',
		block: 'Newest block',
		nodes: 'Connected nodes',
		now: 'Load since this page is open',
		history: 'It fills up while the page stays open.',
		restart: 'Restart Kisinode',
		messages: 'Show the last messages',
		update: (version) => `Version ${version} is out`,
		updateText: 'Run this on the server. Wallet and blocks stay as they are.'
	},
	finger: {
		title: 'Fingerprint',
		login: 'Log in with fingerprint',
		useCode: 'Use the login code instead',
		useFinger: 'Use the fingerprint instead',
		about: 'Log in and approve changes with your finger, your face or the PIN of your device. Once it is set up, every change of the stake needs it, or the login code.',
		none: 'Not set up for this address yet.',
		add: 'Set up fingerprint',
		remove: 'Remove',
		since: (date) => `since ${date}`,
		needsName: 'This needs an address with a name. Open http://localhost:5476 instead of 127.0.0.1, or your own domain.',
		canceled: 'Canceled, or this device has no fingerprint for this address.',
		wrong: 'That was not accepted. Try again, or use the login code.'
	},
	action: {
		register: { title: 'Register', button: 'Register', text: (days) => `You can withdraw your stake at any time, and get it back about ${plural(days, 'day')} later.` },
		add: { title: 'Add stake', button: 'Add stake', text: () => 'It counts from the next election on.' },
		withdraw: {
			title: 'Withdraw',
			button: 'Withdraw',
			text: (days) => `It earns nothing from now on, and can be claimed after about ${plural(days, 'day')}.`
		},
		claim: { title: 'Claim', button: 'Claim', text: () => 'Goes into the wallet of this server.' },
		stop: {
			title: 'Stop the validator',
			button: 'Stop',
			text: () => 'It leaves properly: it votes until the next election has passed without it, for two hours at most. The stake stays where it is, without rewards.'
		},
		start: { title: 'Start the validator', button: 'Start', text: () => 'It checks in again, and votes after the next election.' }
	},
	amount: 'Amount in KISI',
	commission: 'Commission in percent',
	commissionNote: 'What you keep of the rewards of people who delegate to you. It can never be changed.',
	available: (amount) => `${amount} KISI available`,
	all: 'All',
	notAmount: 'Type a number, such as 1000 or 0.5.',
	tooLittle: (amount) => `At least ${amount} KISI.`,
	tooMuch: 'That is more than there is.',
	belowMinimum: (amount) => `Less than ${amount} KISI of your own would be left. The validator then stops voting.`,
	fee: 'Gas, at most',
	registrationFee: 'Registering',
	total: 'Leaves the wallet, at most',
	comesBack: 'Comes back',
	review: 'Review',
	back: 'Change',
	cancel: 'Cancel',
	refused: 'Not sent. The node says:',
	dearer: 'Not sent, because gas has become more expensive. Check the new amount and confirm again.',
	last: { waiting: 'Waiting for a block', done: 'Done', failed: 'Failed' },
	sec: (n) => plural(n, 'second'),
	min: (n) => plural(n, 'minute'),
	hour: (n) => plural(n, 'hour'),
	day: (n) => plural(n, 'day'),
	ago: (time) => `${time} ago`
};

const id: Texts = {
	login: {
		title: 'Validator Anda',
		text: 'Ketik kode masuk yang ditampilkan saat pemasangan.',
		code: 'Kode masuk',
		open: 'Masuk',
		wrong: 'Kode ini salah. Cocokkan dengan yang ada di server.',
		many: 'Terlalu banyak kode salah. Tunggu semenit, lalu coba lagi.',
		lost: 'Server tidak menjawab.',
		forgot: 'Kodenya hilang? Buat yang baru di server:'
	},
	menu: { name: 'Menu', overview: 'Ringkasan', stake: 'Stake', week: 'Absen', server: 'Server', settings: 'Pengaturan' },
	settings: {
		black: 'Gelap',
		dim: 'Redup',
		light: 'Terang',
		system: 'Otomatis',
		help: 'Bantuan dan lainnya',
		guide: 'Panduan validator',
		scan: 'Validator ini di KisiScan',
		source: 'Kode sumber',
		codeText: 'Kode masuk hilang, atau dilihat orang lain? Kode baru mengakhiri semua login. Jalankan ini di server:'
	},
	logout: 'Keluar',
	theme: 'Tampilan',
	language: 'Bahasa',
	lost: 'Server tidak menjawab. Yang tampil mungkin sudah lama.',
	stillOpen: 'Anda masih masuk, karena server tidak menjawab. Coba keluar sekali lagi.',
	connecting: 'Menyambung…',
	phase: {
		none: {
			title: 'Belum jadi validator',
			text: 'Server ini mengikuti jaringan. Daftar untuk ikut memberi suara dan mendapat reward.'
		},
		idle: {
			title: 'Tidak terpilih',
			text: 'Validator ini tidak memberi suara. Tiap jam terpilih 16 dengan stake terbesar, dan masing-masing butuh stake minimal.'
		},
		waits: { title: 'Menunggu pemilihan', text: 'Sudah absen. Mulai memberi suara begitu terpilih.' },
		listening: {
			title: 'Mendengarkan dulu',
			text: 'Sudah terpilih. Paling lama satu setengah jam ia memastikan tidak ada mesin lain yang memakai wallet ini.'
		},
		votes: { title: 'Memberi suara di tiap blok', text: 'Semua berjalan semestinya. Anda tidak perlu melakukan apa-apa.' },
		leaving: {
			title: 'Sedang keluar',
			text: 'Masih memberi suara sampai yang lain bisa jalan tanpanya. Jangan matikan server dulu.'
		},
		stopped: {
			title: 'Berhenti',
			text: 'Tidak ada yang menunggu validator ini, jadi server aman dimatikan. Stake tetap di tempatnya, tanpa reward.'
		},
		sameKey: {
			title: 'Wallet ini dipakai mesin lain',
			text: 'Yang ini berhenti supaya stake tidak terpotong 5%. Matikan mesin yang lain, lalu nyalakan ulang: sudo systemctl restart kisinode'
		},
		banned: {
			title: 'Dilarang',
			text: 'Validator ini pernah memberi suara untuk dua blok berbeda, dan tidak bisa memberi suara lagi. Sisa stake bisa ditarik.'
		}
	},
	syncing: (height) => ({
		title: 'Mengejar blok terbaru',
		text: `Server mengambil blok yang terlewat. Sejauh ini ada ${height}.`
	}),
	soon: {
		title: 'Sudah terdaftar',
		text: 'Validator absen sendiri sekali per jam, dan memberi suara sejak pemilihan sesudahnya. Yang terpilih adalah 16 validator dengan stake terbesar.'
	},
	noWallet: { title: 'Tanpa wallet', text: 'Node ini hanya mengikuti jaringan. Jalankan dengan --wallet untuk menjadi validator.' },
	alone: { title: 'Tidak tersambung', text: 'Tidak ada node lain yang menjawab. Periksa koneksi internet server.' },
	outdated: {
		title: 'Program ini terlalu lama',
		text: 'Jaringan memakai aturan baru yang belum dikenalnya. Perbarui sekarang, karena ia tidak bisa memberi suara sebelum itu.'
	},
	next: (when) => `Pemilihan berikutnya ${when} lagi`,
	nextBlock: 'Pemilihan berikutnya bersama blok berikutnya',
	block: (height, ago) => `Blok ${height}, ${ago}`,
	peers: (n) => `${n} node tersambung`,
	setup: {
		fund: 'Kirim KISI ke server ini',
		fundText: (needed, stake, fee) =>
			`Minimal ${needed} KISI dan sedikit untuk gas: ${stake} jadi stake dan tetap milik Anda, ${fee} biaya pendaftaran.`,
		has: (balance, missing) => `Ada ${balance} KISI. Kurang ${missing}.`,
		enough: (balance) => `Ada ${balance} KISI. Sudah cukup.`,
		register: 'Daftar jadi validator',
		registerText: 'Anda menentukan stake dan komisi. Validator ikut setelah kira-kira satu sampai dua jam.',
		copy: 'Salin alamat',
		copyText: 'Salin',
		copied: 'Tersalin',
		faucet: 'Faucet, 10 KISI per hari'
	},
	week: {
		title: 'Absen 7 hari terakhir',
		uptime: (day, week, month) => `${day} dalam 24 jam, ${week} dalam 7 hari, ${month} dalam 30 hari`,
		seen: 'absen',
		missed: 'terlewat',
		before: 'belum jadi validator',
		open: 'masih bisa absen',
		waiting: 'Satu sel per jam, diisi KisiScan setelah absen pertama.',
		day: '24 jam',
		sevenDays: '7 hari',
		month: '30 hari',
		missedTitle: 'Jam yang terlewat',
		noneMissed: 'Tidak ada dalam 7 hari terakhir.',
		why: 'Validator yang melewatkan absen tidak bisa memberi suara di jam berikutnya, dan tidak mendapat reward untuk jam itu. Biasanya karena server mati atau tidak tersambung.'
	},
	stake: {
		title: 'Stake',
		all: 'Di validator ini',
		own: 'Milik Anda',
		others: 'Titipan orang lain',
		daily: 'Reward per hari',
		dailyNote: 'perkiraan, untuk bagian Anda',
		apr: 'Untuk penitip per tahun',
		votes: 'Bagian suara',
		commission: 'Komisi',
		wallet: 'Bebas di wallet',
		add: 'Tambah stake',
		withdraw: 'Tarik',
		returning: 'Dalam perjalanan kembali',
		nothing: (days) => `Tidak ada. Stake yang ditarik menunggu di sini sekitar ${days} hari.`,
		ready: 'siap',
		readyAt: (when) => `${when} lagi`,
		claim: 'Klaim ke wallet'
	},
	server: {
		title: 'Server',
		cpu: 'Prosesor',
		cores: (n) => `${n} inti`,
		memory: 'Memori',
		disk: 'Disk',
		of: (used, total) => `${used} dari ${total}`,
		node: 'Kisinode',
		up: (time) => `server menyala ${time}`,
		on: 'Server menyala',
		version: 'Versi',
		block: 'Blok terbaru',
		nodes: 'Node tersambung',
		now: 'Beban sejak halaman ini dibuka',
		history: 'Terisi selama halaman ini terbuka.',
		restart: 'Nyalakan ulang Kisinode',
		messages: 'Lihat pesan terakhir',
		update: (version) => `Versi ${version} sudah tersedia`,
		updateText: 'Jalankan ini di server. Wallet dan blok tidak berubah.'
	},
	finger: {
		title: 'Sidik jari',
		login: 'Masuk dengan sidik jari',
		useCode: 'Pakai kode masuk saja',
		useFinger: 'Pakai sidik jari saja',
		about: 'Masuk dan setujui perubahan dengan jari, wajah, atau PIN perangkat Anda. Setelah dipasang, setiap perubahan stake membutuhkannya, atau kode masuk.',
		none: 'Belum dipasang untuk alamat ini.',
		add: 'Pasang sidik jari',
		remove: 'Hapus',
		since: (date) => `sejak ${date}`,
		needsName: 'Ini butuh alamat yang punya nama. Buka http://localhost:5476, bukan 127.0.0.1, atau domain Anda sendiri.',
		canceled: 'Dibatalkan, atau perangkat ini belum punya sidik jari untuk alamat ini.',
		wrong: 'Tidak diterima. Coba lagi, atau pakai kode masuk.'
	},
	action: {
		register: { title: 'Daftar', button: 'Daftar', text: (days) => `Stake bisa ditarik kapan saja, dan kembali sekitar ${days} hari kemudian.` },
		add: { title: 'Tambah stake', button: 'Tambah stake', text: () => 'Dihitung mulai pemilihan berikutnya.' },
		withdraw: {
			title: 'Tarik',
			button: 'Tarik',
			text: (days) => `Mulai sekarang tidak mendapat reward, dan bisa diklaim setelah kira-kira ${days} hari.`
		},
		claim: { title: 'Klaim', button: 'Klaim', text: () => 'Masuk ke wallet server ini.' },
		stop: {
			title: 'Hentikan validator',
			button: 'Hentikan',
			text: () => 'Validator keluar dengan benar: tetap memberi suara sampai pemilihan berikutnya lewat tanpanya, paling lama dua jam. Stake tetap di tempatnya, tanpa reward.'
		},
		start: { title: 'Mulai validator', button: 'Mulai', text: () => 'Validator absen lagi, dan memberi suara setelah pemilihan berikutnya.' }
	},
	amount: 'Jumlah KISI',
	commission: 'Komisi dalam persen',
	commissionNote: 'Bagian Anda dari reward orang yang menitipkan stake. Tidak bisa diubah lagi selamanya.',
	available: (amount) => `Tersedia ${amount} KISI`,
	all: 'Semua',
	notAmount: 'Ketik angka, misalnya 1000 atau 0,5.',
	tooLittle: (amount) => `Minimal ${amount} KISI.`,
	tooMuch: 'Lebih banyak dari yang ada.',
	belowMinimum: (amount) => `Stake sendiri akan tersisa kurang dari ${amount} KISI. Validator lalu berhenti memberi suara.`,
	fee: 'Gas, paling banyak',
	registrationFee: 'Pendaftaran',
	total: 'Keluar dari wallet, paling banyak',
	comesBack: 'Kembali',
	review: 'Periksa',
	back: 'Ubah',
	cancel: 'Batal',
	refused: 'Tidak terkirim. Kata node:',
	dearer: 'Tidak terkirim, karena gas menjadi lebih mahal. Periksa jumlah yang baru, lalu konfirmasi lagi.',
	last: { waiting: 'Menunggu blok', done: 'Selesai', failed: 'Gagal' },
	sec: (n) => `${n} detik`,
	min: (n) => `${n} menit`,
	hour: (n) => `${n} jam`,
	day: (n) => `${n} hari`,
	ago: (time) => `${time} lalu`
};

const stored = (() => {
	try {
		return JSON.parse(localStorage.getItem('settings') ?? '{}');
	} catch {
		return {};
	}
})();

/** The same ones as in the wallet on the web. */
export type Theme = 'black' | 'dim' | 'light' | 'system';
const light = matchMedia('(prefers-color-scheme: light)');

class Settings {
	language = $state<Language>(stored.language ?? (navigator.language.startsWith('id') ? 'id' : 'en'));
	theme = $state<Theme>(stored.theme ?? 'system');

	constructor() {
		this.show();
		light.addEventListener('change', () => this.show());
	}

	set(change: { language?: Language; theme?: Theme }) {
		Object.assign(this, change);
		this.show();
		try {
			localStorage.setItem('settings', JSON.stringify({ language: this.language, theme: this.theme }));
		} catch {
			// Then they only last until the page is closed
		}
	}

	private show() {
		document.documentElement.lang = this.language;
		const automatic = light.matches ? 'light' : 'black';
		// `dim` is what the colors are without a name
		document.documentElement.dataset.theme = this.theme === 'system' ? automatic : this.theme;
	}
}

export const settings = new Settings();
export const t = (): Texts => (settings.language === 'id' ? id : en);

/** A span of time in its largest unit, such as `12 minutes`. */
export function span(seconds: number): string {
	const { sec, min, hour, day } = t();
	if (seconds < 60) return sec(Math.max(0, Math.floor(seconds)));
	if (seconds < 5_400) return min(Math.round(seconds / 60));
	if (seconds < 172_800) return hour(Math.round(seconds / 3_600));
	return day(Math.round(seconds / 86_400));
}
