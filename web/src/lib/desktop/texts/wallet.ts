export const id = {
	title: 'Wallet',
	activity: 'Aktivitas',
	send: {
		title: 'Kirim ke satu atau banyak orang',
		to: 'Ke',
		address: 'Alamat',
		person: 'Nama kontak atau alamat',
		receiver: (n: number) => `Penerima ${n}`,
		amountFor: (n: number) => `Jumlah untuk penerima ${n}, dalam KISI`,
		remove: (n: number) => `Hapus penerima ${n}`,
		add: 'Tambah penerima',
		paste: 'Tempel daftar',
		all: 'Kirim semuanya',
		asset: 'Yang dikirim',
		holds: (amount: string) => `Punya ${amount}`,
		soon: (day: string, clock: string) =>
			`Mengirim ke beberapa orang sekaligus bisa mulai ${day}, pukul ${clock}.`,
		unavailable: 'Jaringan ini belum bisa mengirim ke beberapa orang sekaligus.',
		summary: 'Ringkasan',
		recipients: 'Penerima',
		of: (n: number, most: number) => `${n} dari ${most}`,
		about: (amount: string) => `sekitar ${amount} KISI`,
		left: 'Sisa saldo',
		together: (n: number) =>
			`Satu tanda tangan untuk ${n} orang. Semuanya sampai, atau tidak sama sekali.`,
		review: 'Periksa dan kirim',
		reviewTitle: (n: number) => (n === 1 ? 'Periksa kiriman ini' : `Periksa ${n} kiriman ini`)
	},
	list: {
		title: 'Tempel daftar',
		text: 'Satu orang per baris: nama kontak atau alamat, lalu jumlahnya. Bisa disalin langsung dari spreadsheet.',
		label: 'Daftar',
		example: 'Dewi, 25\nkisi… 12',
		use: 'Pakai daftar ini',
		empty: 'Daftarnya masih kosong.',
		line: (n: number) => `Baris ${n}`,
		noAmount: 'Tidak ada jumlah di akhir baris.',
		badAmount: (text: string, example: string) =>
			`Jumlah ${text} tidak bisa dipakai. Tulis seperti ${example}, tanpa pemisah ribuan.`,
		nobody: (text: string) => `${text} bukan kontak, dan bukan alamat yang benar.`,
		tooMany: (n: number, most: number) =>
			`Paling banyak ${most} orang sekaligus. Dengan daftar ini jadi ${n}.`
	},
	assets: {
		title: 'Aset',
		asset: 'Aset',
		balance: 'Saldo',
		sendToken: (name: string) => `Kirim ${name}`
	},
	table: {
		unsigned: 'Diklaim sebuah token',
		what: 'Apa',
		with: 'Dengan',
		when: 'Kapan',
		amount: 'Jumlah',
		fee: 'Biaya',
		to: (name: string) => `ke ${name}`,
		from: (name: string) => `dari ${name}`,
		in: (name: string) => `di ${name}`,
		people: (n: number) => `ke ${n} orang`,
		validators: (n: number) => `${n} validator`,
		search: 'Cari nama, alamat, jumlah, atau id',
		export: 'Ekspor CSV',
		none: 'Tidak ada yang cocok.'
	},
	csv: {
		time: 'Waktu',
		what: 'Apa',
		with: 'Dengan',
		address: 'Alamat',
		amount: 'Jumlah',
		unit: 'Satuan',
		fee: 'Biaya dalam KISI',
		state: 'Status',
		block: 'Blok',
		id: 'ID transaksi',
		token: 'Kontrak token',
		done: 'Berhasil'
	},
	contacts: {
		send: (name: string) => `Kirim ke ${name}`
	},
	token: {
		send: (symbol: string) => `Kirim ${symbol}`,
		about: 'Tentang token ini',
		symbol: 'Simbol',
		decimals: 'Angka di belakang koma'
	}
};

export const en: typeof id = {
	title: 'Wallet',
	activity: 'Activity',
	send: {
		title: 'Send to one or many',
		to: 'To',
		address: 'Address',
		person: 'Contact name or address',
		receiver: (n) => `Recipient ${n}`,
		amountFor: (n) => `Amount for recipient ${n}, in KISI`,
		remove: (n) => `Remove recipient ${n}`,
		add: 'Add recipient',
		paste: 'Paste a list',
		all: 'Send all',
		asset: 'What to send',
		holds: (amount) => `You have ${amount}`,
		soon: (day, clock) => `Sending to several people at once works from ${day}, ${clock}.`,
		unavailable: 'This network cannot send to several people at once yet.',
		summary: 'Summary',
		recipients: 'Recipients',
		of: (n, most) => `${n} of ${most}`,
		about: (amount) => `about ${amount} KISI`,
		left: 'Left afterwards',
		together: (n) =>
			`One signature covers ${n === 2 ? 'both' : `all ${n}`}. Either all arrive, or none does.`,
		review: 'Review and send',
		reviewTitle: (n) => (n === 1 ? 'Check this payment' : `Check these ${n} payments`)
	},
	list: {
		title: 'Paste a list',
		text: 'One person per line: the name of a contact or an address, then the amount. You can copy it straight from a spreadsheet.',
		label: 'List',
		example: 'Dewi, 25\nkisi… 12',
		use: 'Use this list',
		empty: 'The list is still empty.',
		line: (n) => `Line ${n}`,
		noAmount: 'There is no amount at the end.',
		badAmount: (text, example) =>
			`The amount ${text} does not work. Write it like ${example}, without separators for thousands.`,
		nobody: (text) => `${text} is neither a contact nor a correct address.`,
		tooMany: (n, most) => `At most ${most} people at once. With this list, it would be ${n}.`
	},
	assets: {
		title: 'Assets',
		asset: 'Asset',
		balance: 'Balance',
		sendToken: (name) => `Send ${name}`
	},
	table: {
		unsigned: 'Claimed by a token',
		what: 'What',
		with: 'With',
		when: 'When',
		amount: 'Amount',
		fee: 'Fee',
		to: (name) => `to ${name}`,
		from: (name) => `from ${name}`,
		in: (name) => `in ${name}`,
		people: (n) => `to ${n} people`,
		validators: (n) => `${n} validators`,
		search: 'Search a name, address, amount or id',
		export: 'Export as CSV',
		none: 'Nothing like that.'
	},
	csv: {
		time: 'Time',
		what: 'What',
		with: 'With',
		address: 'Address',
		amount: 'Amount',
		unit: 'Unit',
		fee: 'Fee in KISI',
		state: 'State',
		block: 'Block',
		id: 'Transaction ID',
		token: 'Token contract',
		done: 'Done'
	},
	contacts: {
		send: (name) => `Send to ${name}`
	},
	token: {
		send: (symbol) => `Send ${symbol}`,
		about: 'About this token',
		symbol: 'Symbol',
		decimals: 'Decimals'
	}
};
