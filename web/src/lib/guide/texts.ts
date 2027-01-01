/** The tutorial to run a validator on a server, in both languages. Both must have the same parts.
 * Buttons and states of the dashboard are named as in `dashboard/src/texts.svelte.ts`. */
import type { SettingsLanguage } from '../settings.svelte';

const en = {
	path: '/run-validator',
	home: '/',
	title: 'Run a validator on a server | Kisinode',
	description:
		'Set up a Kisinode validator on a small Linux server with one command: install, open the dashboard, register, update and back up.',
	/** For the header, see landing/Bar.svelte. */
	bar: {
		menu: 'Menu',
		language: 'Language',
		theme: 'Switch between light and dark',
		toTop: 'Back to top',
		open: 'Open the wallet'
	},
	skip: 'Skip to the content',
	heading: 'Run a validator on a server',
	lead: 'One command sets up everything on a small Linux server. It then runs day and night, and you watch it from your own computer or phone.',
	after: 'Run it on the server. Step 2 explains what it does.',
	unreleased: 'The first release is not out yet, so this command does not work for now. Please come back soon.',
	copy: 'Copy',
	copied: 'Copied',
	contents: 'On this page',
	warning: {
		title: 'Never run the same wallet on two machines',
		text: 'The two would vote against each other, and 5% of the stake is lost for good. The validator is also banned. Turn the old machine off before you start a new one.'
	},
	server: {
		short: 'The server',
		title: 'Get a server',
		text: 'A small rented server (VPS) is enough. It has to be on all the time.',
		needs: [
			['System', 'Ubuntu 22.04 or newer, or Debian 12 or newer'],
			['Processor', '1 core, x86-64 or ARM64'],
			['Memory', '1 GB'],
			['Disk', '10 GB'],
			['Network', 'An internet connection. No ports need to be opened.']
		],
		terms: 'Check that the terms of your host allow blockchain nodes. Some do not.'
	},
	install: {
		short: 'Install',
		title: 'Install with one command',
		text: 'Log in to the server with SSH, and paste this line.',
		does: 'What it does:',
		list: [
			'Downloads the program, and checks that its checksum is the expected one.',
			'Makes a new wallet, or restores one from its 24 words. It asks which.',
			'Sets up a service that starts by itself, also after a restart of the server.',
			'Shows the address of the wallet and a login code for the dashboard.'
		],
		words: 'Write down the 24 words on paper. They are shown only once.',
		own: 'Use a new wallet only for this validator. Whoever has root on the server can take it, so do not keep your savings in it.'
	},
	dashboard: {
		short: 'Dashboard',
		title: 'Open the dashboard',
		text: 'The dashboard only listens on the server itself. Run this on your own computer, not on the server, with your user name and the address of the server.',
		command: 'ssh -L 5476:127.0.0.1:5476 user@SERVER-IP',
		open: 'Keep that window open, and visit this address in your browser:',
		code: 'Type the login code that the installer has shown. Under Settings you can then set up your fingerprint, for logging in and for approving changes.'
	},
	fund: {
		short: 'Send KISI',
		title: 'Send KISI to the validator',
		text: 'The dashboard shows the address of its wallet. Send at least 1,010 KISI to it, and a little more for gas.',
		parts: [
			['1,000 KISI', 'are your stake. They stay yours.'],
			['10 KISI', 'are the fee for registering.']
		],
		faucet: 'The faucet gives 10 KISI per day:',
		faucetAfter:
			'That takes long for 1,010, so ask somebody who has KISI. You can also earn more first: delegate what you have in the wallet of the website.'
	},
	register: {
		short: 'Register',
		title: 'Register as a validator',
		text: 'In the dashboard, choose “Register as a validator”. Enter your stake and your commission, the part you keep of the rewards of people who delegate to you (0 to 50%).',
		fixed: 'The commission can never be changed.',
		wait: 'It takes part after about one or two hours. The dashboard shows how far it is:',
		states: [
			['Not a validator yet', 'You have not registered.'],
			['Waiting for the election', 'It has checked in. Elections are every hour.'],
			['Listening first', 'Elected. For up to an hour and a half it makes sure that no other machine uses the wallet.'],
			['Voting on every block', 'Done. Everything runs.'],
			['Not elected', 'Only the 16 validators with the most stake vote. Add stake, or get delegations.']
		]
	},
	later: 'Once it runs',
	domain: {
		short: 'Your own domain',
		title: 'Open it from your phone',
		optional: 'Optional. It needs a domain at Cloudflare, with Zero Trust turned on (the free plan is enough).',
		text: 'Run this on the server, with a name of your domain:',
		command: 'sudo kisinode dashboard connect validator.example.com',
		steps: [
			'The program shows a link that makes an API token with the permissions Tunnel, DNS and Access.',
			'Type the token in the terminal. It is used once and not stored. Delete it in Cloudflare afterwards.',
			'From then on you log in twice: with the code that Cloudflare Access sends to your email, then with the login code of the dashboard.'
		],
		sees: 'Cloudflare can see what the dashboard shows. It never shows your 24 words.',
		remove: 'To remove all of it again:'
	},
	update: {
		short: 'Update',
		title: 'Update',
		text: 'The dashboard tells you when there is a new version. Update with the same line that you installed with. The wallet and the blocks stay, and if the new version does not start, the old one is put back.'
	},
	backup: {
		short: 'Back up and move',
		title: 'Back up, and move to another server',
		text: 'Your backup is the 24 words. These two files together are a backup too. Keep them secret.',
		files: ['/var/lib/kisinode/validator.kisi', '/var/lib/kisinode/password'],
		move: 'To move to a new server, keep this order:',
		steps: [
			'In the dashboard of the old server, press “Stop”.',
			'Wait until it says “Stopped”. That takes up to two hours.',
			'Turn the old server off, and make sure it stays off.',
			'Only then install on the new server, choose to restore, and type the 24 words. Or first copy both files above into the folder /var/lib/kisinode of the new server, and then install: it uses that wallet at once.'
		]
	},
	problems: {
		short: 'Problems',
		title: 'When something is wrong',
		list: [
			['Is it running?', 'sudo systemctl status kisinode'],
			['What did it last say?', 'sudo journalctl -u kisinode -n 50'],
			['Lost the login code? Make a new one.', 'curl -fsSL https://kisinode.kevincode.space/install.sh | sudo sh -s -- code'],
			['Is the server fast enough?', 'kisinode speed']
		],
		uninstallTitle: 'Uninstall',
		uninstall:
			'Stop the validator first, as above. To get your stake back, withdraw it in the dashboard, and claim it 7 days later. This removes the program, and keeps the wallet and the data:',
		uninstallCommand: 'curl -fsSL https://kisinode.kevincode.space/install.sh | sudo sh -s -- uninstall'
	},
	footer: {
		home: 'Kisinode home',
		staking: 'All rules of staking',
		docs: 'Documentation',
		faucet: 'Faucet',
		code: 'Source code'
	}
};

const id: typeof en = {
	path: '/id/run-validator',
	home: '/id',
	title: 'Jalankan validator di server | Kisinode',
	description:
		'Pasang validator Kisinode di server Linux kecil dengan satu perintah: install, buka dashboard, daftar, perbarui, dan cadangkan.',
	bar: {
		menu: 'Menu',
		language: 'Bahasa',
		theme: 'Ganti tema terang atau gelap',
		toTop: 'Kembali ke atas',
		open: 'Buka wallet'
	},
	skip: 'Langsung ke isi',
	heading: 'Jalankan validator di server',
	lead: 'Satu perintah menyiapkan semuanya di server Linux kecil. Setelah itu validator jalan siang malam, dan Anda memantaunya dari komputer atau HP sendiri.',
	after: 'Jalankan di server. Penjelasannya ada di langkah 2.',
	unreleased: 'Rilis pertama belum terbit, jadi perintah ini belum berfungsi. Silakan kembali lagi nanti.',
	copy: 'Salin',
	copied: 'Tersalin',
	contents: 'Isi halaman',
	warning: {
		title: 'Jangan pernah menjalankan wallet yang sama di dua mesin',
		text: 'Keduanya akan memberi suara yang saling bertentangan, lalu 5% stake hilang selamanya. Validatornya juga dilarang ikut lagi. Matikan mesin lama sebelum menyalakan yang baru.'
	},
	server: {
		short: 'Server',
		title: 'Siapkan server',
		text: 'Server sewaan yang kecil (VPS) sudah cukup. Server harus menyala terus.',
		needs: [
			['Sistem', 'Ubuntu 22.04 atau lebih baru, atau Debian 12 atau lebih baru'],
			['Prosesor', '1 inti, x86-64 atau ARM64'],
			['Memori', '1 GB'],
			['Disk', '10 GB'],
			['Jaringan', 'Koneksi internet. Tidak ada port yang perlu dibuka.']
		],
		terms: 'Pastikan aturan penyedia server Anda membolehkan node blockchain. Sebagian tidak.'
	},
	install: {
		short: 'Pasang',
		title: 'Pasang dengan satu perintah',
		text: 'Masuk ke server lewat SSH, lalu tempel baris ini.',
		does: 'Yang dilakukannya:',
		list: [
			'Mengunduh program, lalu memeriksa bahwa checksum-nya sesuai.',
			'Membuat wallet baru, atau memulihkan dari 24 kata. Anda akan ditanya.',
			'Memasang layanan yang menyala sendiri, juga setelah server di-restart.',
			'Menampilkan alamat wallet dan kode masuk dashboard.'
		],
		words: 'Catat 24 kata itu di kertas. Kata-katanya hanya tampil sekali.',
		own: 'Pakai wallet baru khusus untuk validator ini. Siapa pun yang punya akses root di server bisa mengambilnya, jadi jangan simpan tabungan Anda di situ.'
	},
	dashboard: {
		short: 'Dashboard',
		title: 'Buka dashboard',
		text: 'Dashboard hanya bisa diakses dari server itu sendiri. Jalankan perintah ini di komputer Anda, bukan di server, dengan nama pengguna dan alamat server Anda.',
		command: 'ssh -L 5476:127.0.0.1:5476 user@IP-SERVER',
		open: 'Biarkan jendela itu terbuka, lalu buka alamat ini di browser:',
		code: 'Ketik kode masuk yang ditampilkan saat pemasangan. Setelah itu sidik jari bisa dipasang lewat Pengaturan, untuk masuk dan menyetujui perubahan.'
	},
	fund: {
		short: 'Kirim KISI',
		title: 'Kirim KISI ke validator',
		text: 'Dashboard menampilkan alamat wallet-nya. Kirim minimal 1.010 KISI ke sana, ditambah sedikit untuk gas.',
		parts: [
			['1.000 KISI', 'menjadi stake, dan tetap milik Anda.'],
			['10 KISI', 'adalah biaya pendaftaran.']
		],
		faucet: 'Faucet memberi 10 KISI per hari:',
		faucetAfter:
			'Untuk mencapai 1.010 itu lama, jadi mintalah kepada orang yang punya KISI. Anda juga bisa menambahnya dulu dengan menitipkan KISI yang ada lewat wallet di situs.'
	},
	register: {
		short: 'Daftar',
		title: 'Daftar jadi validator',
		text: 'Di dashboard, pilih “Daftar jadi validator”. Isi stake dan komisi, yaitu bagian yang Anda ambil dari reward orang yang menitipkan KISI kepada Anda (0 sampai 50%).',
		fixed: 'Komisi tidak bisa diubah lagi.',
		wait: 'Validator mulai ikut setelah kira-kira satu sampai dua jam. Dashboard menunjukkan sudah sampai mana:',
		states: [
			['Belum jadi validator', 'Anda belum mendaftar.'],
			['Menunggu pemilihan', 'Sudah absen. Pemilihan diadakan setiap jam.'],
			['Mendengarkan dulu', 'Sudah terpilih. Paling lama satu setengah jam ia memastikan tidak ada mesin lain yang memakai wallet itu.'],
			['Memberi suara di tiap blok', 'Selesai. Semua berjalan.'],
			['Tidak terpilih', 'Hanya 16 validator dengan stake terbesar yang memberi suara. Tambah stake, atau cari titipan.']
		]
	},
	later: 'Setelah berjalan',
	domain: {
		short: 'Domain sendiri',
		title: 'Buka dari HP',
		optional: 'Boleh dilewati. Perlu domain di Cloudflare dengan Zero Trust aktif (paket gratis sudah cukup).',
		text: 'Jalankan di server, dengan nama dari domain Anda:',
		command: 'sudo kisinode dashboard connect validator.example.com',
		steps: [
			'Program menampilkan tautan untuk membuat API token dengan izin Tunnel, DNS, dan Access.',
			'Ketik token itu di terminal. Token dipakai sekali dan tidak disimpan. Sesudahnya, hapus token itu di Cloudflare.',
			'Selanjutnya Anda masuk dua kali: dengan kode yang dikirim Cloudflare Access ke email Anda, lalu dengan kode masuk dashboard.'
		],
		sees: 'Cloudflare bisa melihat isi yang ditampilkan dashboard. Dashboard tidak pernah menampilkan 24 kata Anda.',
		remove: 'Untuk menghapus semuanya lagi:'
	},
	update: {
		short: 'Perbarui',
		title: 'Perbarui',
		text: 'Dashboard memberi tahu kalau ada versi baru. Perbarui dengan baris yang sama seperti saat memasang. Wallet dan blok tidak berubah, dan kalau versi baru gagal menyala, versi lama dipasang kembali.'
	},
	backup: {
		short: 'Cadangan dan pindah',
		title: 'Cadangan, dan pindah server',
		text: 'Cadangan Anda adalah 24 kata. Dua berkas ini, bersama-sama, juga bisa jadi cadangan. Rahasiakan.',
		files: ['/var/lib/kisinode/validator.kisi', '/var/lib/kisinode/password'],
		move: 'Kalau pindah ke server baru, ikuti urutan ini:',
		steps: [
			'Di dashboard server lama, tekan “Hentikan”.',
			'Tunggu sampai statusnya “Berhenti”. Paling lama dua jam.',
			'Matikan server lama, dan pastikan tidak menyala lagi.',
			'Baru setelah itu pasang di server baru, pilih pulihkan, lalu ketik 24 kata. Atau salin dulu kedua berkas di atas ke folder /var/lib/kisinode di server baru, lalu pasang: wallet-nya langsung dipakai.'
		]
	},
	problems: {
		short: 'Masalah',
		title: 'Kalau ada masalah',
		list: [
			['Apakah validator jalan?', 'sudo systemctl status kisinode'],
			['Apa pesan terakhirnya?', 'sudo journalctl -u kisinode -n 50'],
			['Kode masuk hilang? Buat yang baru.', 'curl -fsSL https://kisinode.kevincode.space/install.sh | sudo sh -s -- code'],
			['Apakah server cukup cepat?', 'kisinode speed']
		],
		uninstallTitle: 'Copot pemasangan',
		uninstall:
			'Hentikan validator dulu, seperti di atas. Untuk mengambil stake, tarik lewat dashboard, lalu klaim 7 hari kemudian. Perintah ini menghapus program, tetapi wallet dan data tetap ada:',
		uninstallCommand: 'curl -fsSL https://kisinode.kevincode.space/install.sh | sudo sh -s -- uninstall'
	},
	footer: {
		home: 'Beranda Kisinode',
		staking: 'Semua aturan staking',
		docs: 'Dokumentasi',
		faucet: 'Faucet',
		code: 'Kode sumber'
	}
};

export type GuideTexts = typeof en;
export const guide: Record<SettingsLanguage, GuideTexts> = { en, id };
