import usb.core
import usb.util
import struct
import sys

dev = usb.core.find(idVendor=0x045e, idProduct=0x02c4)
if dev is None:
    print("Device not found")
    sys.exit(1)

dev.set_configuration()

# Claim interface 0
usb.util.claim_interface(dev, 0)

# Build PktRequest (24 bytes)
# u32 magic, cmdseq, reply_len, cmd, reserved0, param0
# REQUEST_MAGIC = 0x06022009
magic = 0x06022009
cmdseq = 0
reply_len = 0
cmd = 0x2b
reserved0 = 0
param0 = 1

data = struct.pack('<IIIIII', magic, cmdseq, reply_len, cmd, reserved0, param0)

print(f"Sending bytes: {data.hex()}")

try:
    res = dev.write(0x02, data, timeout=5000)
    print(f"Sent {res} bytes")

    # Read response
    try:
        reply = dev.read(0x81, 512, timeout=5000)
        print(f"Reply: {reply}")
    except Exception as e:
        print(f"Read error: {e}")

except Exception as e:
    print(f"Write error: {e}")

usb.util.release_interface(dev, 0)
