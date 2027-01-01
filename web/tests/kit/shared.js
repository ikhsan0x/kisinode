export default async function (test, log) {
	const rani = await test.Person.create('Rani');
	log(`${rani.address}`);
	await rani.go('more');
	await rani.picture('more');
}
