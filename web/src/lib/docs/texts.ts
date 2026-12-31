/** Words around the documentation, in both languages. Both must have the same parts. */
import type { SettingsLanguage } from '../settings.svelte';

const en = {
	name: 'Documentation',
	/** For the header, see landing/Bar.svelte. */
	bar: {
		menu: 'Menu',
		language: 'Language',
		theme: 'Switch between light and dark',
		toTop: 'Back to top',
		open: 'Open the wallet'
	},
	skip: 'Skip to the content',
	groups: { guides: 'Guides', specs: 'How it works inside', kips: 'Proposals (KIPs)' },
	allKips: 'All proposals',
	plan: 'Plan of the project (GitHub)',
	onThisPage: 'On this page',
	previous: 'Previous',
	next: 'Next',
	github: 'See this page on GitHub',
	englishOnly: '',
	copy: 'Copy',
	copied: 'Copied',
	search: {
		open: 'Search',
		title: 'Search the documentation',
		placeholder: 'What are you looking for?',
		close: 'Close',
		loading: 'Loading…',
		failed: 'The search could not be loaded. Check your connection and try again.',
		none: 'Nothing found.',
		hint: 'Type a word. Arrows choose, Enter opens, Escape closes.',
		results: (n: number) => (n === 1 ? '1 result' : `${n} results`)
	},
	footer: { home: 'Kisinode home', faucet: 'Faucet', code: 'Source code' }
};

export type DocsTexts = typeof en;

const id: DocsTexts = {
	name: 'Dokumentasi',
	bar: {
		menu: 'Menu',
		language: 'Bahasa',
		theme: 'Ganti tema terang atau gelap',
		toTop: 'Kembali ke atas',
		open: 'Buka wallet'
	},
	skip: 'Langsung ke isi',
	groups: { guides: 'Panduan', specs: 'Cara kerja di dalam', kips: 'Proposal (KIP)' },
	allKips: 'Semua proposal',
	plan: 'Rencana proyek (GitHub)',
	onThisPage: 'Di halaman ini',
	previous: 'Sebelumnya',
	next: 'Berikutnya',
	github: 'Lihat halaman ini di GitHub',
	englishOnly: 'Halaman ini hanya tersedia dalam bahasa Inggris.',
	copy: 'Salin',
	copied: 'Tersalin',
	search: {
		open: 'Cari',
		title: 'Cari di dokumentasi',
		placeholder: 'Apa yang Anda cari?',
		close: 'Tutup',
		loading: 'Memuat…',
		failed: 'Pencarian tidak bisa dimuat. Periksa koneksi Anda, lalu coba lagi.',
		none: 'Tidak ada yang cocok.',
		hint: 'Ketik sebuah kata. Panah untuk memilih, Enter untuk membuka, Escape untuk menutup.',
		results: (n: number) => `${n} hasil`
	},
	footer: { home: 'Beranda Kisinode', faucet: 'Faucet', code: 'Kode sumber' }
};

export const docs: Record<SettingsLanguage, DocsTexts> = { en, id };
