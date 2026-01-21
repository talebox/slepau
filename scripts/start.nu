
use env.nu *
use stop.nu *

export def main [] {
	stop_force
	load_env_dev
	
	/bin/env scripts/start.sh
}

export def run [] {
	load_env_dev
	
	cargo run
}

# Sets up the development environment
# For new clones of the repo
export def dev_setup [] {
	load_env_dev
	
	mkdir config/nginx/logs
	mkdir keys
	mkdir .tmp/vreji_db
	cargo run --bin gen_key
}

export def run_web [script] {
	load_env_dev
	
	enter web
		if $script == 'clean' {
			rm -rf .parcel-cache dist
		} else if $script == 'watch' {
			# Clean first
			rm -rf dist
			yarn $script
		} else {
			yarn $script
		}
}
export def run_auth [] {
	load_env_dev
	open "config/auth/dev.toml" | load-env
	
	cargo run --bin auth
}
export def run_chunk [] {
	load_env_dev
	open "config/chunk/dev.toml" | load-env
	
	cargo run --bin chunk
}
export def run_media [] {
	load_env_dev
	open "config/media/dev.toml" | load-env
	
	cargo run --bin media
}
export def run_vreji [] {
	load_env_dev
	open "config/vreji/dev.toml" | load-env
	
	cargo run --bin vreji
}
export def run_lasna [] {
	load_env_dev
	open "config/vreji/dev.toml" | load-env
	
	cargo run --bin lasna
}
export def run_samn [] {
	load_env_dev
	open "config/samn/dev.toml" | load-env
	
	cargo run --release --bin samn
}
export def run_zarci [] {
	load_env_dev
	open "config/zarci/dev.toml" | load-env
	
	cargo run --release --bin zarci
}
export def build_media [] {
	load_env_dev
	open "config/media/dev.toml" | load-env
	
	cargo build --bin media
}
export def run_nginx [] {
	$env.WEB_DIR = $"(pwd)/web/dist"

	enter config/nginx
		sudo -E ./nginx.sh
}

export def test [package] {
	load_env_dev
	
	# cargo test --package $package -- --nocapture
	cargo test --package $package
}
export def bench [package] {
	load_env_dev
	
	cargo bench --package $package -- --nocapture
}

export def check [] {
	load_env_dev
	
	cargo check
}