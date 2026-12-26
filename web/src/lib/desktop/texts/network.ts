export const id = {
	title: 'Jaringan',
	map: 'Peta node',
	mapSettings: 'Setelan peta',
	rules: 'Aturan',
	gasLimit: 'Batas gas per blok',
	target: 'Target gas per blok',
	size: 'Ukuran blok',
	slot: 'Panjang slot',
	lowest: 'Biaya dasar terendah',
	seconds: (n: number) => `${n} detik`,
	million: (n: string) => `${n} juta`,
	then: (now: string, later: string) => `${now}, lalu ${later}`,
	upgrade: (time: string, slot: string) => `Pembaruan berikutnya ${time} lagi, slot ${slot}`,
	brings: {
		extended: 'sesi, kiriman ke banyak orang, dan angka acak',
		contracts: 'smart contract',
		staking: 'staking',
		rules: 'batas gas baru'
	},
	/** Such as `Sesi dan batas gas baru, 27 Desember 14:30.` */
	change: (parts: string[], when: string) => {
		const text = parts.length ? parts.join('; ') : 'aturan baru';
		return `${text[0].toUpperCase()}${text.slice(1)}. ${when}.`;
	},
	ready: 'Node Anda sudah siap.',
	notReady: 'Muat ulang halaman ini sebelum itu, supaya node Anda ikut.',
	noUpgrade: 'Belum ada pembaruan yang dijadwalkan.',
	ownRules: 'Dari node Anda sendiri. Node publik tidak menjawab, jadi sisanya tidak ditampilkan.',
	nodes: 'Node',
	node: 'Node',
	kind: 'Jenis',
	server: 'Server',
	browser: 'Browser',
	answers: 'Menjawab dalam',
	since: 'Terhubung selama',
	thisBrowser: 'Browser ini',
	costs: 'Biaya saat ini',
	send: 'Kirim KISI',
	inSession: 'Kirim dalam sesi',
	costNote: 'Dihitung dari harga gas saat ini.'
};

export const en: typeof id = {
	title: 'Network',
	map: 'Node map',
	mapSettings: 'Settings of the map',
	rules: 'Rules',
	gasLimit: 'Gas limit of a block',
	target: 'Gas target of a block',
	size: 'Size of a block',
	slot: 'Length of a slot',
	lowest: 'Lowest base fee',
	seconds: (n) => `${n} seconds`,
	million: (n) => `${n} million`,
	then: (now, later) => `${now}, then ${later}`,
	upgrade: (time, slot) => `Next upgrade in ${time}, slot ${slot}`,
	brings: {
		extended: 'sessions, payments to many and random numbers',
		contracts: 'smart contracts',
		staking: 'staking',
		rules: 'new gas limits'
	},
	change: (parts, when) => {
		const text = parts.length ? parts.join('; ') : 'new rules';
		return `${text[0].toUpperCase()}${text.slice(1)}. ${when}.`;
	},
	ready: 'Your node is ready.',
	notReady: 'Reload this page before then, so that your node can take part.',
	noUpgrade: 'No upgrade is planned.',
	ownRules: 'From your own node. The public node does not answer, so the rest is missing.',
	nodes: 'Nodes',
	node: 'Node',
	kind: 'Kind',
	server: 'Server',
	browser: 'Browser',
	answers: 'Answers in',
	since: 'Connected for',
	thisBrowser: 'This browser',
	costs: 'What things cost',
	send: 'Send KISI',
	inSession: 'Send in a session',
	costNote: 'From the gas price of this moment.'
};
