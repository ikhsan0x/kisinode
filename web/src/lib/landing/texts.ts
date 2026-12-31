/** Everything on the landing page, in both languages. Both must have the same parts. */
import type { SettingsLanguage } from '../settings.svelte';

const en = {
	path: '/',
	title: 'Kisinode: post-quantum blockchain in your hand',
	description:
		'A post-quantum blockchain for learning. Open a page, and your browser is a node that checks every block itself.',
	skip: 'Skip to the content',
	menu: 'Menu',
	language: 'Language',
	theme: 'Switch between light and dark',
	toTop: 'Back to top',
	open: 'Open the wallet',
	again: 'Play again',
	copy: 'Copy',
	copied: 'Copied',
	nav: { how: 'How it works', quantum: 'Post-quantum', staking: 'Staking', contracts: 'Contracts', questions: 'Questions', docs: 'Docs' },
	hero: {
		title: 'Post-quantum blockchain in your hand',
		text: 'Open a page, and your browser becomes a node that checks every block itself.',
		how: 'See how it works',
		note: 'A test network for learning. Its coins have no value.',
		blocks: 'The newest blocks of the network',
		logo: 'Kisinode. Press to play the opening again.',
		newest: (height: string, ago: string) => `Block ${height}, ${ago}. Final.`,
		live: 'Live from the network',
		quiet: 'The network does not answer right now.'
	},
	ago: {
		now: 'just now',
		minutes: (n: number) => (n === 1 ? '1 minute ago' : `${n} minutes ago`),
		hours: (n: number) => (n === 1 ? '1 hour ago' : `${n} hours ago`)
	},
	how: {
		title: 'Your browser is a node',
		text: 'No server tells you your balance. The page downloads the blocks, checks every signature, and passes them on to other browsers.',
		places: [
			['A server', 'has the newest block'],
			['Your browser', 'checks it, then passes it on'],
			['Another browser', 'checks it too']
		],
		points: [
			'Browsers connect to each other directly.',
			'Your 24 words and your keys never leave the device.',
			'Works on phones, with nothing to install.'
		]
	},
	quantum: {
		title: 'Made for the time after quantum computers',
		text: 'A large quantum computer could forge the signatures of most blockchains. Kisinode signs with ML-DSA-44, a standard that is made to withstand it. The price is size.',
		sizes: [
			['Ethereum, ECDSA', 65],
			['Kisinode, ML-DSA-44', 2420]
		] as [name: string, bytes: number][],
		bytes: (n: string) => `${n} bytes`,
		scale: 'Each hexagon is 64 bytes of one signature.',
		measure: 'Measure it on this device',
		busy: 'Measuring…',
		result: (sign: string, check: string) =>
			`Your device signs in ${sign} ms and checks a signature in ${check} ms.`,
		note: 'Loads about 1 MB of code. Nothing is sent.',
		failed: 'This browser cannot run it.'
	},
	finality: {
		title: 'Final in seconds',
		text: 'More than two thirds of the votes accept a block before it is recorded. So the chain never forks, and no payment is ever undone.',
		steps: [
			'One validator proposes a block',
			'The others check it and vote',
			'More than 2/3 agree, and it is final'
		],
		offline: 'One of four may be offline.',
		scene: 'Four validators vote on a block. One of them is offline.'
	},
	staking: {
		title: 'One billion KISI in 40 years',
		text: 'New KISI appear every hour. They go to validators, to everybody who delegates to them, and to a pool that fills the faucet.',
		year: 'Year',
		total: (n: number) => `KISI at the end of year ${n}`,
		daily: 'New KISI per day',
		chart: 'All KISI that exist, from the start to year 40',
		points: [
			'Delegate in the wallet. Your KISI stay yours.',
			'Up to 16 validators, elected every hour by their stake.',
			'A validator that votes twice loses 5%.'
		],
		server: 'Run a validator on your own server',
		serverPath: '/run-validator'
	},
	contracts: {
		title: 'Solidity, as you know it',
		text: 'Compile with Foundry, Hardhat or Remix, and read with viem or ethers. Or create a token in the wallet, without any code.',
		live: 'What this token answers on the network',
		waiting: 'Asking the network…',
		quiet: 'The network does not answer right now.',
		chain: 'Network number',
		rpc: 'RPC address',
		guide: 'Read the guide'
	},
	start: {
		title: 'Start in a minute',
		steps: [
			['Create a wallet', 'With a passkey or 24 words, right in your browser.', 'Open the wallet'],
			['Get free KISI', 'The faucet gives 10 KISI per day to everybody.', 'Open the faucet'],
			['Look inside', 'KisiScan shows every block, payment and contract of the network.', 'Open KisiScan']
		]
	},
	limits: {
		title: 'What we cannot promise',
		list: [
			['KISI have no value', 'This is a test network for learning, not an investment.'],
			['Nobody has audited it', 'Not even the signature library was checked by independent experts.'],
			['Connections are not post-quantum yet', 'The signatures are. The encryption between browsers will follow once WebRTC has it.'],
			['It is small', 'A few servers hold most of the votes today. Anybody can become a validator.'],
			['It can change', 'Updates change the rules, and in the worst case the network starts again.']
		]
	},
	questions: {
		title: 'Questions',
		list: [
			['Does my browser mine?', 'No. It checks signatures, which takes less than 2% of one processor core while the network is quiet.'],
			['What happens when I close the page?', 'Your node stops, and your KISI stay on the network. The next time, it catches up on what it has missed.'],
			['Why are there no blocks when nobody sends anything?', 'A block is final because validators have voted for it, not because of the blocks after it. Empty blocks would only use up data.'],
			['Can I use MetaMask?', 'Only to look. Its signatures are not post-quantum, so the network refuses them. The Kisinode wallet signs instead.'],
			['Can I become a validator?', 'Yes, with a stake of 1,000 KISI and a computer that stays on. What others delegate to you counts too.']
		]
	},
	end: { title: 'Be a node', code: 'Source code', docs: 'Docs', faucet: 'Faucet', speed: 'Speed test' }
};

export type LandingTexts = typeof en;

const id: LandingTexts = {
	path: '/id',
	title: 'Kisinode: blockchain post-quantum di tangan Anda',
	description:
		'Blockchain post-quantum untuk belajar. Buka satu halaman, dan browser Anda menjadi node yang memeriksa setiap blok sendiri.',
	skip: 'Langsung ke isi',
	menu: 'Menu',
	language: 'Bahasa',
	theme: 'Ganti tema terang atau gelap',
	toTop: 'Kembali ke atas',
	open: 'Buka wallet',
	again: 'Putar lagi',
	copy: 'Salin',
	copied: 'Tersalin',
	nav: { how: 'Cara kerja', quantum: 'Post-quantum', staking: 'Staking', contracts: 'Kontrak', questions: 'Tanya jawab', docs: 'Dokumen' },
	hero: {
		title: 'Blockchain post-quantum di tangan Anda',
		text: 'Buka satu halaman, dan browser Anda menjadi node yang memeriksa setiap blok sendiri.',
		how: 'Lihat cara kerjanya',
		note: 'Jaringan uji untuk belajar. Koinnya tidak bernilai uang.',
		blocks: 'Blok terbaru jaringan ini',
		logo: 'Kisinode. Tekan untuk memutar lagi pembukanya.',
		newest: (height, ago) => `Blok ${height}, ${ago}. Final.`,
		live: 'Langsung dari jaringan',
		quiet: 'Jaringan sedang tidak menjawab.'
	},
	ago: {
		now: 'baru saja',
		minutes: (n) => `${n} menit lalu`,
		hours: (n) => `${n} jam lalu`
	},
	how: {
		title: 'Browser Anda adalah node',
		text: 'Tidak ada server yang memberi tahu saldo Anda. Halaman ini mengunduh bloknya, memeriksa setiap tanda tangan, lalu meneruskannya ke browser lain.',
		places: [
			['Sebuah server', 'punya blok terbaru'],
			['Browser Anda', 'memeriksa, lalu meneruskan'],
			['Browser lain', 'ikut memeriksa']
		],
		points: [
			'Browser saling terhubung langsung.',
			'24 kata dan kunci Anda tidak pernah keluar dari perangkat.',
			'Bisa di HP, tanpa memasang apa pun.'
		]
	},
	quantum: {
		title: 'Dibuat untuk masa setelah komputer kuantum',
		text: 'Komputer kuantum yang besar bisa memalsukan tanda tangan kebanyakan blockchain. Kisinode memakai ML-DSA-44, standar yang dibuat untuk menahannya. Harganya adalah ukuran.',
		sizes: [
			['Ethereum, ECDSA', 65],
			['Kisinode, ML-DSA-44', 2420]
		],
		bytes: (n) => `${n} byte`,
		scale: 'Setiap heksagon adalah 64 byte dari satu tanda tangan.',
		measure: 'Ukur di perangkat ini',
		busy: 'Mengukur…',
		result: (sign, check) =>
			`Perangkat Anda menandatangani dalam ${sign} ms dan memeriksa satu tanda tangan dalam ${check} ms.`,
		note: 'Memuat ±1 MB kode. Tidak ada yang dikirim.',
		failed: 'Browser ini tidak bisa menjalankannya.'
	},
	finality: {
		title: 'Final dalam hitungan detik',
		text: 'Lebih dari dua pertiga suara menyetujui blok sebelum dicatat. Jadi rantai tidak pernah bercabang, dan tidak ada kiriman yang dibatalkan.',
		steps: [
			'Satu validator mengusulkan blok',
			'Yang lain memeriksa dan memberi suara',
			'Lebih dari 2/3 setuju, dan blok itu final'
		],
		offline: 'Satu dari empat boleh mati.',
		scene: 'Empat validator memberi suara untuk satu blok. Salah satunya mati.'
	},
	staking: {
		title: 'Satu miliar KISI dalam 40 tahun',
		text: 'KISI baru muncul setiap jam. Penerimanya validator, siapa pun yang menitipkan stake, dan kas yang mengisi faucet.',
		year: 'Tahun',
		total: (n) => `KISI di akhir tahun ke-${n}`,
		daily: 'KISI baru per hari',
		chart: 'Semua KISI yang ada, dari awal sampai tahun ke-40',
		points: [
			'Titipkan lewat wallet. KISI-nya tetap milik Anda.',
			'Paling banyak 16 validator, dipilih setiap jam menurut stake.',
			'Validator yang memberi dua suara kehilangan 5%.'
		],
		server: 'Jalankan validator di server Anda sendiri',
		serverPath: '/id/run-validator'
	},
	contracts: {
		title: 'Solidity seperti biasa',
		text: 'Kompilasi dengan Foundry, Hardhat, atau Remix, lalu baca dengan viem atau ethers. Atau buat token di wallet tanpa menulis kode.',
		live: 'Jawaban token ini di jaringan',
		waiting: 'Bertanya ke jaringan…',
		quiet: 'Jaringan sedang tidak menjawab.',
		chain: 'Nomor jaringan',
		rpc: 'Alamat RPC',
		guide: 'Baca panduannya'
	},
	start: {
		title: 'Mulai dalam satu menit',
		steps: [
			['Buat wallet', 'Dengan passkey atau 24 kata, langsung di browser Anda.', 'Buka wallet'],
			['Ambil KISI gratis', 'Faucet memberi 10 KISI per hari untuk siapa pun.', 'Buka faucet'],
			['Lihat isinya', 'KisiScan menampilkan setiap blok, kiriman, dan kontrak di jaringan.', 'Buka KisiScan']
		]
	},
	limits: {
		title: 'Yang tidak bisa kami janjikan',
		list: [
			['KISI tidak bernilai uang', 'Ini jaringan uji untuk belajar, bukan investasi.'],
			['Belum pernah diaudit', 'Library tanda tangannya pun belum diperiksa ahli independen.'],
			['Koneksinya belum post-quantum', 'Tanda tangannya sudah. Enkripsi antar browser menyusul setelah WebRTC mendukungnya.'],
			['Masih kecil', 'Sebagian besar suara masih dipegang beberapa server. Siapa pun bisa menjadi validator.'],
			['Bisa berubah', 'Pembaruan mengubah aturannya, dan dalam keadaan terburuk jaringan diulang dari awal.']
		]
	},
	questions: {
		title: 'Tanya jawab',
		list: [
			['Apakah browser saya menambang?', 'Tidak. Browser hanya memeriksa tanda tangan, kurang dari 2% satu inti prosesor saat jaringan sepi.'],
			['Apa yang terjadi kalau halamannya ditutup?', 'Node Anda berhenti, dan KISI Anda tetap ada di jaringan. Saat dibuka lagi, node mengejar yang terlewat.'],
			['Kenapa tidak ada blok kalau tidak ada yang mengirim?', 'Blok final karena validator sudah memberi suara, bukan karena blok sesudahnya. Blok kosong hanya menghabiskan kuota.'],
			['Bisa pakai MetaMask?', 'Hanya untuk melihat. Tanda tangannya tidak post-quantum, jadi jaringan menolaknya. Yang menandatangani adalah wallet Kisinode.'],
			['Bisakah saya menjadi validator?', 'Bisa, dengan stake 1.000 KISI dan komputer yang terus menyala. Titipan orang lain ikut dihitung.']
		]
	},
	end: { title: 'Jadilah node', code: 'Kode sumber', docs: 'Dokumen', faucet: 'Faucet', speed: 'Uji kecepatan' }
};

export const landing: Record<SettingsLanguage, LandingTexts> = { en, id };
