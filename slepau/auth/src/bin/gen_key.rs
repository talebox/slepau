use auth::keys;

fn main() {
	println!(
		"\
	Generates a public/secret key if nonexistent.\n\
	On K_PUBLIC:'{}' and K_SECRET:'{}'\n\
	\n\
	Service tokens are signed with K_SECRET and verified with K_PUBLIC.\n\
	\n\
	--force  will generate and write always\n\
	",
		common::utils::K_PUBLIC.as_str(),
		common::utils::K_SECRET.as_str()
	);

	let force = std::env::args_os().any(|a| a == "--force");
	match keys::generate(force) {
		Ok(keys::GeneratedKeys::AlreadyThere) => println!("Keys found!"),
		Ok(keys::GeneratedKeys::Minted { secret, public }) => {
			eprintln!("done!");
			println!("Wrote {secret}, {public}");
		},
		Err(e) => {
			eprintln!("Failed: {e}");
			std::process::exit(1);
		},
	}
}
