cargo run -- message --title "Confirm" --text "Continue?" --buttons yes-no --icon question --default-button two
cargo run -- message --title "Warning" --text "Unsaved changes." --buttons yes-no-cancel --icon warning --rtl
--right-align
cargo run -- message --title "Confirm" --text "Continue?" --api ex-w --language-id 1033
cargo run -- message --title "Done" --text "Finished." --api indirect-w --icon information
