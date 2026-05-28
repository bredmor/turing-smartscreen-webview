mod device;
mod rev_a;
mod simulated;

pub use device::{create_device, DisplayDevice};
pub use rev_a::{pack_command, pack_orientation_packet, RevACommand, RevADevice};
pub use simulated::SimulatedDevice;

