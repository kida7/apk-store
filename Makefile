APPBIN = target/aarch64-unknown-linux-musl/release/apkvision-store
STAGE = out/stage/Apps/ApkVisionStore

all: app

app:
	cargo build --release

release: app
	rm -rf out/stage out/apkvision-store.zip
	mkdir -p $(STAGE)
	cp $(APPBIN) $(STAGE)/
	cp trimui/launch.sh trimui/config.json trimui/icon.png trimui/cacert.pem $(STAGE)/
	chmod +x $(STAGE)/launch.sh $(STAGE)/apkvision-store
	cd out/stage && zip -qr ../apkvision-store.zip Apps
	@echo "Built release package: out/apkvision-store.zip"

clean:
	cargo clean
	rm -rf out

.PHONY: all app release clean
