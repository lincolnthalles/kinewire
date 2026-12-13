# Kinewire

Kinewire exposes the Xbox One Kinect (Kinect V2) as a PipeWire camera on Linux.

## Language

**Color session**: A period of active color streaming, started by client demand and ended by
**Standby**, shutdown, or device failure.
_Avoid_: capture session, streaming session

**Color stream**: The live color frame flow from the Kinect device to PipeWire during a
**Color session**.
_Avoid_: capture loop, video feed

**Standby**: The daemon state in which no client consumes frames; PipeWire stays registered and
the Kinect device is released.
_Avoid_: idle, sleep

**Wake**: The transition from **Standby** to a **Color session** when a client begins consuming
frames.
_Avoid_: resume, restart
