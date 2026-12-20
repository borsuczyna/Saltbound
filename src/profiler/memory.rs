//! GPU memory: our own allocations grouped by the source file that made them, and the driver's
//! heap budgets (VK_EXT_memory_budget) when the device reports them.

use std::collections::HashMap;
use std::panic::Location;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AllocationKind {
	Buffer,
	Image,
}

#[derive(Clone, Copy)]
struct Allocation {
	group: &'static str,
	kind: AllocationKind,
	bytes: u64,
}

/// Live bytes and allocation count of one group.
#[derive(Clone, Debug, Default)]
pub struct GroupUsage {
	pub group: &'static str,
	pub buffer_bytes: u64,
	pub image_bytes: u64,
	pub allocations: u32,
}

impl GroupUsage {
	pub fn bytes(&self) -> u64 {
		self.buffer_bytes + self.image_bytes
	}
}

/// One memory heap as the driver sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeapBudget {
	pub device_local: bool,
	pub size: u64,
	/// Bytes the process uses / may use; 0 without VK_EXT_memory_budget.
	pub usage: u64,
	pub budget: u64,
}

struct Registry {
	allocations: HashMap<u64, Allocation>,
	groups: HashMap<&'static str, &'static str>,
}

static REGISTRY: Mutex<Option<Registry>> = Mutex::new(None);
static HEAPS: Mutex<Vec<HeapBudget>> = Mutex::new(Vec::new());

/// Records a device memory allocation (`memory` is the raw handle) made at `location`.
pub fn track_allocation(memory: u64, bytes: u64, kind: AllocationKind, location: &'static Location<'static>) {
	let Ok(mut registry) = REGISTRY.lock() else { return };
	let registry = registry.get_or_insert_with(|| Registry { allocations: HashMap::new(), groups: HashMap::new() });
	let file = location.file();
	let group = *registry.groups.entry(file).or_insert_with(|| Box::leak(group_of(file).into_boxed_str()));
	registry.allocations.insert(memory, Allocation { group, kind, bytes });
}

/// Forgets a freed allocation.
pub fn track_free(memory: u64) {
	if let Ok(mut registry) = REGISTRY.lock() {
		if let Some(registry) = registry.as_mut() {
			registry.allocations.remove(&memory);
		}
	}
}

/// Live allocations per group, largest first.
pub fn groups() -> Vec<GroupUsage> {
	let mut totals: HashMap<&'static str, GroupUsage> = HashMap::new();
	if let Ok(registry) = REGISTRY.lock() {
		for allocation in registry.iter().flat_map(|registry| registry.allocations.values()) {
			let usage = totals.entry(allocation.group).or_insert_with(|| GroupUsage { group: allocation.group, ..Default::default() });
			match allocation.kind {
				AllocationKind::Buffer => usage.buffer_bytes += allocation.bytes,
				AllocationKind::Image => usage.image_bytes += allocation.bytes,
			}
			usage.allocations += 1;
		}
	}
	let mut groups: Vec<GroupUsage> = totals.into_values().collect();
	groups.sort_by(|a, b| b.bytes().cmp(&a.bytes()).then(a.group.cmp(b.group)));
	groups
}

pub fn set_heaps(heaps: Vec<HeapBudget>) {
	if let Ok(mut stored) = HEAPS.lock() {
		*stored = heaps;
	}
}

pub fn heaps() -> Vec<HeapBudget> {
	HEAPS.lock().map(|heaps| heaps.clone()).unwrap_or_default()
}

/// "src/renderer/flora/resources.rs" -> "renderer/flora"; "src/renderer/targets.rs" -> "renderer/targets".
fn group_of(file: &str) -> String {
	let path = file.replace('\\', "/");
	let path = path.strip_prefix("src/").unwrap_or(&path);
	let path = path.strip_suffix(".rs").unwrap_or(path);
	let path = path.strip_suffix("/mod").unwrap_or(path);
	path.split('/').take(2).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
	use super::group_of;

	#[test]
	fn groups_by_subsystem() {
		assert_eq!(group_of("src/renderer/flora/resources.rs"), "renderer/flora");
		assert_eq!(group_of("src\\renderer\\targets.rs"), "renderer/targets");
		assert_eq!(group_of("src/sim/water/mod.rs"), "sim/water");
		assert_eq!(group_of("src/sim/mod.rs"), "sim");
	}
}
