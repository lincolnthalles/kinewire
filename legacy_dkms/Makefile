KDIR ?= /lib/modules/$(shell uname -r)/build
PWD := $(shell pwd)
BUILD_DIR := $(PWD)/build
OBJ_DIR := $(BUILD_DIR)/.obj
SRC_DIR := $(PWD)/src

all:
	@mkdir -p $(OBJ_DIR)
	@ln -sf $(SRC_DIR)/*.[ch] $(OBJ_DIR)/
	@ln -sf $(PWD)/Kbuild $(OBJ_DIR)/Kbuild
	@ln -sf $(PWD)/Kbuild $(OBJ_DIR)/Makefile
	$(MAKE) -C $(KDIR) M=$(OBJ_DIR) src=$(OBJ_DIR) modules
	@cp $(OBJ_DIR)/*.ko $(BUILD_DIR)/

clean:
	@if [ -d $(OBJ_DIR) ]; then \
		$(MAKE) -C $(KDIR) M=$(OBJ_DIR) src=$(OBJ_DIR) clean; \
	fi
	@rm -rf $(BUILD_DIR)

install: all
	@echo "Installing and loading module..."
	@sudo mkdir -p /lib/modules/$(shell uname -r)/kernel/drivers/media/usb/gspca
	@sudo cp $(BUILD_DIR)/*.ko /lib/modules/$(shell uname -r)/kernel/drivers/media/usb/gspca/
	@sudo depmod -a
	@sudo modprobe -r gspca_main || true
	@sudo modprobe videodev
	@sudo modprobe gspca_main
	@sudo modprobe gspca_kinect2
	@echo "Installation complete."

uninstall:
	@echo "Unloading and removing module..."
	@sudo modprobe -r gspca_kinect2 || true
	@sudo modprobe -r gspca_main || true
	@sudo rm -f /lib/modules/$(shell uname -r)/kernel/drivers/media/usb/gspca/gspca_kinect2.ko
	@sudo rm -f /lib/modules/$(shell uname -r)/kernel/drivers/media/usb/gspca/gspca_main.ko
	@sudo depmod -a
	@echo "Uninstallation complete."
