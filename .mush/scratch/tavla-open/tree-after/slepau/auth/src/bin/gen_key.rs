use auth::keys;

fn main() {
	println!(
		"\
	Generates a public/secret key if nonexistent.\n\
	On '{}' and '{}'\n\
	\n\
	Service tokens are signed with secret.k and verified with public.k.\n\
	Both are flat in the box's home ($TALEBOX_DATA, or beside the binary).\n\
	\n\
	--force  will generate and write always\n\
	",
		keys::public().display(),
		keys::secret().display()
	);

	let force = std::env::args_os().any(|a| a == "--force");
	match keys::generate(force) {
		Ok(keys::GeneratedKeys::AlreadyThere) => println!("Keys found!"),
		Ok(keys::GeneratedKeys::Minted { secret, public }) => {
			eprintln!("done!");
			println!("Wrote {}, {}", secret.display(), public.display());
		},
		Err(e) => {
			eprintln!("Failed: {e}");
			std::process::exit(1);
		},
	}
}
