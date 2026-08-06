use auth::keys;

fn main() {
	println!(
		"\
	Generates a private/public/secret key if nonexistent.\n\
	On K_PRIVATE:'{}', K_PUBLIC:'{}', and K_SECRET:'{}'\n\
	\n\
	Tokens are signed with K_SECRET and verified with K_PUBLIC.\n\
	K_PRIVATE (symmetric) is legacy, kept only so older slepau still boot;\n\
	nothing mints or verifies with it anymore.\n\
	\n\
	--force  will generate and write always\n\
	",
		common::utils::K_PRIVATE.as_str(),
		common::utils::K_PUBLIC.as_str(),
		common::utils::K_SECRET.as_str()
	);

	let force = std::env::args_os().any(|a| a == "--force");
	match keys::generate(force) {
		Ok(keys::GeneratedKeys::AlreadyThere) => println!("Keys found!"),
		Ok(keys::GeneratedKeys::Minted {
			secret,
			public,
			private,
		}) => {
			eprintln!("done!");
			println!("Wrote {secret}, {public}, {private}");
		},
		Err(e) => {
			eprintln!("Failed: {e}");
			std::process::exit(1);
		},
	}
}
