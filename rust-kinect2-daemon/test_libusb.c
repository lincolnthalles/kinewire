#include <libusb-1.0/libusb.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define KINECT_VID 0x045e
#define KINECT_PID 0x02c4

#define REQUEST_MAGIC 0x06022009
#define RESPONSE_MAGIC 0x0A6FE000
#define KCMD_SET_STREAMING 0x2B

struct PktRequest {
  uint32_t magic;
  uint32_t cmdseq;
  uint32_t reply_len;
  uint32_t cmd;
  uint32_t reserved0;
  uint32_t param[8];
} __attribute__((packed));

int main() {
  libusb_context *ctx = NULL;
  int r;
  r = libusb_init(&ctx);
  if (r < 0) {
    printf("Init Error %d\n", r);
    return 1;
  }

  libusb_device_handle *dev_handle =
      libusb_open_device_with_vid_pid(ctx, KINECT_VID, KINECT_PID);
  if (dev_handle == NULL) {
    printf("Cannot open device\n");
    libusb_exit(ctx);
    return 1;
  }

  // Detach kernel driver
  if (libusb_kernel_driver_active(dev_handle, 0) == 1) {
    libusb_detach_kernel_driver(dev_handle, 0);
  }
  if (libusb_kernel_driver_active(dev_handle, 1) == 1) {
    libusb_detach_kernel_driver(dev_handle, 1);
  }

  // Claim interfaces 0 and 1
  r = libusb_claim_interface(dev_handle, 0);
  if (r < 0) {
    printf("Cannot claim interface 0\n");
    return 1;
  }
  r = libusb_claim_interface(dev_handle, 1);
  if (r < 0) {
    printf("Cannot claim interface 1\n");
    return 1;
  }

  struct PktRequest req;
  memset(&req, 0, sizeof(req));
  req.magic = REQUEST_MAGIC;
  req.cmdseq = 0;
  req.reply_len = 0;
  req.cmd = KCMD_SET_STREAMING;
  req.param[0] = 1; // Start cmd

  // Send 24 bytes (magic, cmdseq, reply_len, cmd, reserved0, param0)
  int actual_length = 0;
  printf("Sending 24 bytes...\n");
  r = libusb_bulk_transfer(dev_handle, 0x02, (unsigned char *)&req, 24,
                           &actual_length, 5000);
  if (r == 0 && actual_length == 24) {
    printf("Send successful.\n");
  } else {
    printf("Send error: %d, actual length: %d\n", r, actual_length);
  }

  // Read completion packet (128 bytes, using size of struct kinect2_response =
  // 512 buffer)
  unsigned char response[512];
  int recv_len = 0;
  r = libusb_bulk_transfer(dev_handle, 0x81, response, sizeof(response),
                           &recv_len, 5000);
  if (r == 0) {
    printf("Recv successful. Bytes read: %d\n", recv_len);
    uint32_t *resp_u32 = (uint32_t *)response;
    if (resp_u32[0] == RESPONSE_MAGIC) {
      printf("Magic matched! Seq: %u\n", resp_u32[1]);
    } else {
      printf("Magic mismatched! %08x\n", resp_u32[0]);
    }
  } else {
    printf("Recv error: %d, bytes read: %d\n", r, recv_len);
  }

  libusb_release_interface(dev_handle, 0);
  libusb_release_interface(dev_handle, 1);
  libusb_close(dev_handle);
  libusb_exit(ctx);

  return 0;
}
