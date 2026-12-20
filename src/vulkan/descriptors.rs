//! The single global descriptor set layout shared by every pipeline.
//!
//! Binding numbers mirror `shaders/bindings.glsl`. The simulation core (bindings 150-159) keeps its
//! ping-pong pairs in descriptor arrays and selects the slot with a parity mask, so one set serves
//! every pass; passes still name the set variant they bind.

use ash::vk;

use super::buffer::Buffer;
use super::context::VulkanContext;
use super::image::Image;

pub const SET_VARIANTS: usize = 1;

/// Binding indices (must match bindings.glsl).
pub mod binding {
	pub const GLOBALS: u32 = 0;
	pub const SKY_VIEW: u32 = 1;
	pub const TRANSMITTANCE: u32 = 2;
	pub const MULTI_SCATTER: u32 = 3;
	pub const AERIAL: u32 = 4;
	pub const SKY_SH: u32 = 5;
	pub const TRANSMITTANCE_STORE: u32 = 6;
	pub const MULTI_SCATTER_STORE: u32 = 7;
	pub const SKY_VIEW_STORE: u32 = 8;
	pub const AERIAL_STORE: u32 = 9;
	pub const OCEAN_H0: u32 = 10;
	pub const OCEAN_SPECTRUM: u32 = 11;
	pub const OCEAN_DISPLACEMENT_STORE: u32 = 12;
	pub const OCEAN_NORMAL_STORE: u32 = 13;
	pub const OCEAN_DISPLACEMENT: u32 = 14;
	pub const OCEAN_NORMAL: u32 = 15;
	pub const COUNTERS: u32 = 32;
	pub const SCENE_COLOR: u32 = 33;
	pub const SCENE_DEPTH: u32 = 34;
	pub const CAUSTICS_STORE: u32 = 35;
	pub const CAUSTICS: u32 = 36;
	pub const POST_A_SAMPLED: u32 = 37;
	pub const POST_B_SAMPLED: u32 = 38;
	pub const POST_A_STORE: u32 = 39;
	pub const POST_B_STORE: u32 = 40;
	// ---- A1 ----
	// (bindings 41-49 reserved for the ocean agent; none used yet)
	// ---- A4 ----
	pub const GI_RADIANCE_STORE: u32 = 70;
	pub const GI_RADIANCE: u32 = 71;
	pub const GI_CACHE_STORE: u32 = 72;
	pub const GI_CACHE: u32 = 73;
	pub const SCENE_AMBIENT: u32 = 74;
	pub const SCENE_HDR_STORE: u32 = 75;
	// ---- A5 ---- (TAA, reserved range 80-89)
	pub const TAA_HISTORY: u32 = 80;
	pub const TAA_HISTORY_NEXT_STORE: u32 = 81;
	pub const TAA_DEPTH: u32 = 82;
	pub const TAA_OUTPUT_STORE: u32 = 83;
	// ---- /A5 ----
	// ---- Sand (90-109) ----
	/// Height changes the main grid took over for the fine relief (r32i, relief texel slots).
	pub const SAND_FINE_CHANGE_STORE: u32 = 95;
	/// Height changes of the main grid by grains and held sand (r32i, sand cells).
	pub const SAND_CELL_CHANGE_STORE: u32 = 96;
	pub const SAND_PARTICLES: u32 = 97;
	pub const SAND_PARTICLE_CONTROL: u32 = 98;
	pub const SAND_CLUMPS: u32 = 99;
	pub const CLUMP_SURFACE_STORE: u32 = 100;
	pub const CLUMP_SURFACE: u32 = 101;
	// ---- Sand particles (106-109) ----
	pub const SAND_PARTICLE_SCRATCH: u32 = 106;
	pub const SAND_PARTICLE_SHADOW: u32 = 107;
	pub const SAND_PARTICLE_LAYER: u32 = 108;
	pub const SAND_PARTICLE_LIGHT: u32 = 109;
	// ---- /Sand particles ----
	pub const SAND_CLUMP_FIELD: u32 = 104;
	// ---- Beach material (140-142) ----
	pub const MINERALS: u32 = 140;
	pub const RELIEF: u32 = 141;
	pub const REST_HEIGHT: u32 = 142;
	// ---- Audio (130-139) ----
	pub const ACOUSTIC_BINS: u32 = 130;
	// ---- Rocks (120-129) ----
	pub const ROCK_FIELD: u32 = 120;
	pub const ROCK_GRIDS: u32 = 121;
	pub const ROCK_SDF: u32 = 122;
	pub const ROCK_SDF_STORE: u32 = 123;
	pub const ROCK_WETNESS: u32 = 126;
	pub const ROCK_WETNESS_STORE: u32 = 127;
	/// Baked surface point and normal per archetype and wetness texel (rock_surface.glsl).
	pub const ROCK_SURFACE: u32 = 215;
	// ---- Simulation core (150-169), see shaders/common/sim_images.glsl ----
	pub const SIM_PARAMS: u32 = 150;
	pub const SIM_RGBA32: u32 = 151;
	pub const SIM_RGBA32_STORE: u32 = 152;
	pub const SIM_R32: u32 = 153;
	pub const SIM_R32_STORE: u32 = 154;
	pub const SIM_RG32: u32 = 155;
	pub const SIM_RG32_STORE: u32 = 156;
	pub const SIM_RGBA16: u32 = 157;
	pub const SIM_RGBA16_STORE: u32 = 158;
	pub const SAND_TILES: u32 = 159;
	// ---- Fine sand relief (160-165), see shaders/common/sand_relief.glsl ----
	pub const SAND_RELIEF: u32 = 160;
	pub const SAND_RELIEF_STORE: u32 = 161;
	pub const SAND_RELIEF_TILES: u32 = 162;
	pub const SAND_RELIEF_FRESH: u32 = 163;
	pub const SAND_RELIEF_BANK: u32 = 164;
	pub const SAND_TRANSIT: u32 = 165;
	// ---- Body probes (170-179) ----
	pub const PROBE_QUESTIONS: u32 = 170;
	pub const PROBE_ANSWERS: u32 = 171;
	// ---- Ground cover (190-201), see shaders/common/ground_map.glsl, shaders/litter and
	// shaders/terrain/floor ----
	pub const GROUND_MAP: u32 = 190;
	pub const LITTER_MAP: u32 = 191;
	pub const SOIL: u32 = 192;
	pub const SOIL_STORE: u32 = 193;
	pub const LITTER_WASH: u32 = 194;
	pub const LITTER_WASH_STORE: u32 = 195;
	pub const GROUND_PARAMS: u32 = 196;
	pub const LITTER_DRAW: u32 = 197;
	pub const LITTER_MESHES: u32 = 198;
	pub const FLOOR_ALBEDO: u32 = 199;
	pub const FLOOR_NORMAL: u32 = 200;
	pub const FLOOR_SURFACE: u32 = 201;
	// ---- Palm bark (202-205), see shaders/flora/flora_bark.glsl; 205 is reserved ----
	pub const BARK_ALBEDO: u32 = 202;
	pub const BARK_NORMAL: u32 = 203;
	pub const BARK_SURFACE: u32 = 204;
	// ---- Vegetation (180-189), see docs/flora.md ----
	pub const FLORA_VERTICES: u32 = 180;
	pub const FLORA_INSTANCES: u32 = 181;
	pub const FLORA_MODELS: u32 = 182;
	pub const FLORA_VISIBLE: u32 = 183;
	pub const FLORA_FRAME: u32 = 184;
	pub const FLORA_BEND: u32 = 185;
	pub const SUN_SHADOW: u32 = 186;
	pub const FLORA_CANOPY: u32 = 187;
	pub const FLORA_GROUND: u32 = 188;
	/// Shrubs and tussocks that fell apart this frame (206; 202-205 are kept for the bark textures).
	pub const FLORA_BROKEN: u32 = 206;

	// ---- Soil carried by dug sand (210-214), see docs/swash_port.md ----
	pub const SAND_CELL_SOIL_STORE: u32 = 210;
}

/// Every resource the global set refers to. Ping-pong pairs are indexed by parity.
pub struct BindingSources<'a> {
	pub beach: &'a crate::sim::beach::Beach,
	pub globals: &'a Buffer,
	pub globals_range: vk::DeviceSize,
	pub sky_view: &'a Image,
	pub transmittance: &'a Image,
	pub multi_scatter: &'a Image,
	pub aerial: &'a Image,
	pub sky_sh: &'a Buffer,
	pub ocean_h0: &'a Buffer,
	pub ocean_spectrum: &'a Image,
	pub ocean_displacement: &'a Image,
	pub ocean_normal: &'a Image,
	pub counters: &'a Buffer,
	pub scene_color: &'a Image,
	pub scene_depth: &'a Image,
	pub caustics: &'a Image,
	pub post_a: &'a Image,
	pub post_b: &'a Image,
	// ---- A4 ----
	pub gi_radiance: &'a Image,
	pub gi_cache: &'a Image,
	pub scene_ambient: &'a Image,
	pub scene_hdr: &'a Image,
	// ---- A5 ----
	pub taa_history: &'a Image,
	pub taa_history_next: &'a Image,
	pub taa_depth: &'a Image,
	pub taa_output: &'a Image,
	// ---- /A5 ----
	pub sand: &'a crate::sim::sand::SandResources,
	pub relief: &'a crate::sim::sand_relief::resources::ReliefResources,
	// ---- Simulation core ----
	pub sim_params: &'a Buffer,
	pub sand_tiles: &'a Buffer,
	pub sim_images: &'a crate::sim::images::SimImages,
	// ---- Audio ----
	pub acoustic_bins: &'a Buffer,
	pub rocks: &'a crate::renderer::rocks::RockResources,
	// ---- Body probes ----
	pub probe_questions: &'a Buffer,
	pub probe_answers: &'a Buffer,
	// ---- Ground cover ----
	pub ground: &'a crate::renderer::litter::resources::GroundResources,
	// ---- Vegetation ----
	pub flora: &'a crate::renderer::flora::FloraResources,
}

pub struct Samplers {
	pub linear_clamp: vk::Sampler,
	pub linear_repeat: vk::Sampler,
	pub nearest_clamp: vk::Sampler,
	/// Bilinear, clamped, with mip levels: the simulation arrays (the drawn water surface has mips).
	pub linear_clamp_mips: vk::Sampler,
	/// Bilinear, repeating, with mip levels: the fine sand relief, which wraps around.
	pub linear_repeat_mips: vk::Sampler,
	// ---- A1 ----
	/// Trilinear + anisotropic repeat sampler for the ocean displacement / slope mip chains.
	pub ocean: vk::Sampler,
}

pub struct GlobalDescriptors {
	pub layout: vk::DescriptorSetLayout,
	pub pipeline_layout: vk::PipelineLayout,
	pool: vk::DescriptorPool,
	pub sets: [vk::DescriptorSet; SET_VARIANTS],
	pub samplers: Samplers,
}

enum Resource {
	Image { binding: u32, kind: vk::DescriptorType, info: vk::DescriptorImageInfo },
	Images { binding: u32, kind: vk::DescriptorType, infos: Vec<vk::DescriptorImageInfo> },
	Buffer { binding: u32, kind: vk::DescriptorType, info: vk::DescriptorBufferInfo },
}

impl GlobalDescriptors {
	pub fn new(context: &VulkanContext) -> Self {
		use binding::*;
		use vk::DescriptorType as Kind;
		let mut layout_bindings = Vec::new();
		let mut add_array = |index: u32, kind: Kind, count: u32| {
			layout_bindings.push(
				vk::DescriptorSetLayoutBinding::default()
					.binding(index)
					.descriptor_type(kind)
					.descriptor_count(count)
					.stage_flags(vk::ShaderStageFlags::ALL),
			);
		};
		// ---- Simulation core: one array per texel format ----
		{
			use crate::sim::images::slot;
			add_array(SIM_RGBA32, Kind::COMBINED_IMAGE_SAMPLER, slot::RGBA32_COUNT as u32);
			add_array(SIM_RGBA32_STORE, Kind::STORAGE_IMAGE, slot::RGBA32_COUNT as u32);
			add_array(SIM_R32, Kind::COMBINED_IMAGE_SAMPLER, slot::R32_COUNT as u32);
			add_array(SIM_R32_STORE, Kind::STORAGE_IMAGE, slot::R32_COUNT as u32);
			add_array(SIM_RG32, Kind::COMBINED_IMAGE_SAMPLER, slot::RG32_SAMPLED as u32);
			add_array(SIM_RG32_STORE, Kind::STORAGE_IMAGE, slot::RG32_STORAGE as u32);
			add_array(SIM_RGBA16, Kind::COMBINED_IMAGE_SAMPLER, slot::RGBA16_COUNT as u32);
			add_array(SIM_RGBA16_STORE, Kind::STORAGE_IMAGE, slot::RGBA16_COUNT as u32);
			add_array(SIM_PARAMS, Kind::STORAGE_BUFFER, 1);
			add_array(SAND_TILES, Kind::STORAGE_BUFFER, 1);
			add_array(SAND_RELIEF, Kind::COMBINED_IMAGE_SAMPLER, 1);
			add_array(SAND_RELIEF_STORE, Kind::STORAGE_IMAGE, crate::sim::sand_relief::resources::MIPS);
			for index in [SAND_RELIEF_TILES, SAND_RELIEF_FRESH, SAND_RELIEF_BANK, SAND_TRANSIT] {
				add_array(index, Kind::STORAGE_BUFFER, 1);
			}
		}
		let mut add = |index: u32, kind: Kind| add_array(index, kind, 1);
		add(GLOBALS, Kind::UNIFORM_BUFFER_DYNAMIC);
		for index in [SKY_VIEW, TRANSMITTANCE, MULTI_SCATTER, AERIAL] {
			add(index, Kind::COMBINED_IMAGE_SAMPLER);
		}
		add(SKY_SH, Kind::STORAGE_BUFFER);
		for index in [TRANSMITTANCE_STORE, MULTI_SCATTER_STORE, SKY_VIEW_STORE, AERIAL_STORE] {
			add(index, Kind::STORAGE_IMAGE);
		}
		add(OCEAN_H0, Kind::STORAGE_BUFFER);
		for index in [OCEAN_SPECTRUM, OCEAN_DISPLACEMENT_STORE, OCEAN_NORMAL_STORE] {
			add(index, Kind::STORAGE_IMAGE);
		}
		for index in [OCEAN_DISPLACEMENT, OCEAN_NORMAL] {
			add(index, Kind::COMBINED_IMAGE_SAMPLER);
		}
		add(COUNTERS, Kind::STORAGE_BUFFER);
		for index in [SCENE_COLOR, SCENE_DEPTH, CAUSTICS, POST_A_SAMPLED, POST_B_SAMPLED] {
			add(index, Kind::COMBINED_IMAGE_SAMPLER);
		}
		for index in [CAUSTICS_STORE, POST_A_STORE, POST_B_STORE] {
			add(index, Kind::STORAGE_IMAGE);
		}
		// ---- A4 ----
		for index in [GI_RADIANCE_STORE, GI_CACHE_STORE, SCENE_HDR_STORE] {
			add(index, Kind::STORAGE_IMAGE);
		}
		for index in [GI_RADIANCE, GI_CACHE, SCENE_AMBIENT] {
			add(index, Kind::COMBINED_IMAGE_SAMPLER);
		}
		// ---- A5 ----
		for index in [TAA_HISTORY, TAA_DEPTH] {
			add(index, Kind::COMBINED_IMAGE_SAMPLER);
		}
		for index in [TAA_HISTORY_NEXT_STORE, TAA_OUTPUT_STORE] {
			add(index, Kind::STORAGE_IMAGE);
		}
		// ---- /A5 ----
		for index in [SAND_FINE_CHANGE_STORE, SAND_CELL_CHANGE_STORE, SAND_CELL_SOIL_STORE, CLUMP_SURFACE_STORE] {
			add(index, Kind::STORAGE_IMAGE);
		}
		for index in [CLUMP_SURFACE, MINERALS, RELIEF, REST_HEIGHT] {
			add(index, Kind::COMBINED_IMAGE_SAMPLER);
		}
		for index in [SAND_PARTICLES, SAND_PARTICLE_CONTROL, SAND_CLUMPS, SAND_CLUMP_FIELD] {
			add(index, Kind::STORAGE_BUFFER);
		}
		// ---- Sand particles (106-109) ----
		for index in [SAND_PARTICLE_SCRATCH, SAND_PARTICLE_SHADOW, SAND_PARTICLE_LAYER, SAND_PARTICLE_LIGHT] {
			add(index, Kind::STORAGE_BUFFER);
		}
		// ---- /Sand particles ----
		// ---- Audio ----
		add(ACOUSTIC_BINS, Kind::STORAGE_BUFFER);
		// ---- Rocks ----
		for index in [ROCK_FIELD, ROCK_GRIDS, ROCK_SURFACE] {
			add(index, Kind::STORAGE_BUFFER);
		}
		for index in [ROCK_SDF, ROCK_WETNESS] {
			add(index, Kind::COMBINED_IMAGE_SAMPLER);
		}
		for index in [ROCK_SDF_STORE, ROCK_WETNESS_STORE] {
			add(index, Kind::STORAGE_IMAGE);
		}
		// ---- Body probes ----
		for index in [PROBE_QUESTIONS, PROBE_ANSWERS] {
			add(index, Kind::STORAGE_BUFFER);
		}
		// ---- Vegetation ----
		for index in [FLORA_VERTICES, FLORA_INSTANCES, FLORA_MODELS, FLORA_VISIBLE, FLORA_FRAME, FLORA_BEND, FLORA_GROUND, FLORA_BROKEN] {
			add(index, Kind::STORAGE_BUFFER);
		}
		for index in [SUN_SHADOW, FLORA_CANOPY, BARK_ALBEDO, BARK_NORMAL, BARK_SURFACE] {
			add(index, Kind::COMBINED_IMAGE_SAMPLER);
		}
		// ---- Ground cover ----
		for index in [GROUND_MAP, LITTER_MAP, LITTER_WASH, FLOOR_ALBEDO, FLOOR_NORMAL, FLOOR_SURFACE] {
			add(index, Kind::COMBINED_IMAGE_SAMPLER);
		}
		add(LITTER_WASH_STORE, Kind::STORAGE_IMAGE);
		for index in [GROUND_PARAMS, LITTER_DRAW, LITTER_MESHES] {
			add(index, Kind::STORAGE_BUFFER);
		}
		add_array(SOIL, Kind::COMBINED_IMAGE_SAMPLER, 2);
		add_array(SOIL_STORE, Kind::STORAGE_IMAGE, 2);

		unsafe {
			let layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&layout_bindings);
			let layout = context.device.create_descriptor_set_layout(&layout_info, None).unwrap();
			let push_range = vk::PushConstantRange::default()
				.stage_flags(vk::ShaderStageFlags::ALL)
				.offset(0)
				.size(64);
			let set_layouts = [layout];
			let push_ranges = [push_range];
			let pipeline_layout_info = vk::PipelineLayoutCreateInfo::default()
				.set_layouts(&set_layouts)
				.push_constant_ranges(&push_ranges);
			let pipeline_layout =
				context.device.create_pipeline_layout(&pipeline_layout_info, None).unwrap();

			let count = SET_VARIANTS as u32;
			let pool_sizes = [
				vk::DescriptorPoolSize::default().ty(Kind::UNIFORM_BUFFER_DYNAMIC).descriptor_count(count),
				vk::DescriptorPoolSize::default()
					.ty(Kind::COMBINED_IMAGE_SAMPLER)
					.descriptor_count(count * descriptors_of(&layout_bindings, Kind::COMBINED_IMAGE_SAMPLER)),
				vk::DescriptorPoolSize::default()
					.ty(Kind::STORAGE_IMAGE)
					.descriptor_count(count * descriptors_of(&layout_bindings, Kind::STORAGE_IMAGE)),
				vk::DescriptorPoolSize::default()
					.ty(Kind::STORAGE_BUFFER)
					.descriptor_count(count * descriptors_of(&layout_bindings, Kind::STORAGE_BUFFER)),
			];
			let pool_info = vk::DescriptorPoolCreateInfo::default()
				.max_sets(count)
				.pool_sizes(&pool_sizes);
			let pool = context.device.create_descriptor_pool(&pool_info, None).unwrap();
			let all_layouts = [layout; SET_VARIANTS];
			let allocate_info = vk::DescriptorSetAllocateInfo::default()
				.descriptor_pool(pool)
				.set_layouts(&all_layouts);
			let sets: [vk::DescriptorSet; SET_VARIANTS] =
				context.device.allocate_descriptor_sets(&allocate_info).unwrap().try_into().unwrap();

			let make_sampler = |filter: vk::Filter, mode: vk::SamplerAddressMode| {
				let info = vk::SamplerCreateInfo::default()
					.mag_filter(filter)
					.min_filter(filter)
					.address_mode_u(mode)
					.address_mode_v(mode)
					.address_mode_w(mode)
					.max_lod(0.0);
				context.device.create_sampler(&info, None).unwrap()
			};
			let samplers = Samplers {
				linear_clamp: make_sampler(vk::Filter::LINEAR, vk::SamplerAddressMode::CLAMP_TO_EDGE),
				linear_repeat: make_sampler(vk::Filter::LINEAR, vk::SamplerAddressMode::REPEAT),
				nearest_clamp: make_sampler(vk::Filter::NEAREST, vk::SamplerAddressMode::CLAMP_TO_EDGE),
				linear_clamp_mips: Self::create_mip_sampler(context, vk::SamplerAddressMode::CLAMP_TO_EDGE),
				linear_repeat_mips: Self::create_mip_sampler(context, vk::SamplerAddressMode::REPEAT),
				// ---- A1 ----
				ocean: Self::create_ocean_sampler(context),
			};
			Self { layout, pipeline_layout, pool, sets, samplers }
		}
	}

	fn create_mip_sampler(context: &VulkanContext, mode: vk::SamplerAddressMode) -> vk::Sampler {
		let info = vk::SamplerCreateInfo::default()
			.mag_filter(vk::Filter::LINEAR)
			.min_filter(vk::Filter::LINEAR)
			.mipmap_mode(vk::SamplerMipmapMode::LINEAR)
			.address_mode_u(mode)
			.address_mode_v(mode)
			.address_mode_w(mode)
			.min_lod(0.0)
			.max_lod(vk::LOD_CLAMP_NONE);
		unsafe { context.device.create_sampler(&info, None).unwrap() }
	}

	// ---- A1 ----
	fn create_ocean_sampler(context: &VulkanContext) -> vk::Sampler {
		let info = vk::SamplerCreateInfo::default()
			.mag_filter(vk::Filter::LINEAR)
			.min_filter(vk::Filter::LINEAR)
			.mipmap_mode(vk::SamplerMipmapMode::LINEAR)
			.address_mode_u(vk::SamplerAddressMode::REPEAT)
			.address_mode_v(vk::SamplerAddressMode::REPEAT)
			.address_mode_w(vk::SamplerAddressMode::REPEAT)
			.anisotropy_enable(true)
			.max_anisotropy(16.0)
			.min_lod(0.0)
			.max_lod(vk::LOD_CLAMP_NONE);
		unsafe { context.device.create_sampler(&info, None).unwrap() }
	}

	/// Index of the descriptor set every pass binds.
	pub fn variant() -> usize {
		0
	}

	/// Rewrites every set variant. Call at startup and after render targets are recreated.
	pub fn write(&self, context: &VulkanContext, sources: &BindingSources) {
		for variant in 0..SET_VARIANTS {
			let resources = self.collect(sources);
			let writes: Vec<_> = resources
				.iter()
				.map(|resource| match resource {
					Resource::Image { binding, kind, info } => vk::WriteDescriptorSet::default()
						.dst_set(self.sets[variant])
						.dst_binding(*binding)
						.descriptor_type(*kind)
						.image_info(std::slice::from_ref(info)),
					Resource::Images { binding, kind, infos } => vk::WriteDescriptorSet::default()
						.dst_set(self.sets[variant])
						.dst_binding(*binding)
						.descriptor_type(*kind)
						.image_info(infos),
					Resource::Buffer { binding, kind, info } => vk::WriteDescriptorSet::default()
						.dst_set(self.sets[variant])
						.dst_binding(*binding)
						.descriptor_type(*kind)
						.buffer_info(std::slice::from_ref(info)),
				})
				.collect();
			unsafe { context.device.update_descriptor_sets(&writes, &[]) };
		}
	}

	fn collect(&self, sources: &BindingSources) -> Vec<Resource> {
		use binding::*;
		use vk::DescriptorType as Kind;
		let samplers = &self.samplers;
		let mut list = Vec::new();
		let storage = |binding: u32, image: &Image| Resource::Image {
			binding,
			kind: Kind::STORAGE_IMAGE,
			info: vk::DescriptorImageInfo::default()
				.image_view(image.view)
				.image_layout(vk::ImageLayout::GENERAL),
		};
		let sampled = |binding: u32, image: &Image, sampler: vk::Sampler| Resource::Image {
			binding,
			kind: Kind::COMBINED_IMAGE_SAMPLER,
			info: vk::DescriptorImageInfo::default()
				.image_view(image.sampled_view)
				.sampler(sampler)
				.image_layout(if image.aspect == vk::ImageAspectFlags::DEPTH {
					vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL
				} else {
					vk::ImageLayout::GENERAL
				}),
		};
		let buffer = |binding: u32, kind: Kind, buffer: &Buffer, range: vk::DeviceSize| {
			Resource::Buffer {
				binding,
				kind,
				info: vk::DescriptorBufferInfo::default()
					.buffer(buffer.buffer)
					.offset(0)
					.range(range),
			}
		};

		list.push(buffer(GLOBALS, Kind::UNIFORM_BUFFER_DYNAMIC, sources.globals, sources.globals_range));
		list.push(sampled(MINERALS, &sources.beach.minerals, samplers.ocean));
		list.push(sampled(RELIEF, &sources.beach.relief, samplers.ocean));
		list.push(sampled(REST_HEIGHT, &sources.beach.rest, samplers.linear_clamp));
		list.push(sampled(SKY_VIEW, sources.sky_view, samplers.linear_clamp));
		list.push(sampled(TRANSMITTANCE, sources.transmittance, samplers.linear_clamp));
		list.push(sampled(MULTI_SCATTER, sources.multi_scatter, samplers.linear_clamp));
		list.push(sampled(AERIAL, sources.aerial, samplers.linear_clamp));
		list.push(buffer(SKY_SH, Kind::STORAGE_BUFFER, sources.sky_sh, vk::WHOLE_SIZE));
		list.push(storage(TRANSMITTANCE_STORE, sources.transmittance));
		list.push(storage(MULTI_SCATTER_STORE, sources.multi_scatter));
		list.push(storage(SKY_VIEW_STORE, sources.sky_view));
		list.push(storage(AERIAL_STORE, sources.aerial));
		list.push(buffer(OCEAN_H0, Kind::STORAGE_BUFFER, sources.ocean_h0, vk::WHOLE_SIZE));
		list.push(storage(OCEAN_SPECTRUM, sources.ocean_spectrum));
		list.push(storage(OCEAN_DISPLACEMENT_STORE, sources.ocean_displacement));
		list.push(storage(OCEAN_NORMAL_STORE, sources.ocean_normal));
		list.push(sampled(OCEAN_DISPLACEMENT, sources.ocean_displacement, samplers.ocean));
		list.push(sampled(OCEAN_NORMAL, sources.ocean_normal, samplers.ocean));

		list.push(buffer(COUNTERS, Kind::STORAGE_BUFFER, sources.counters, vk::WHOLE_SIZE));
		list.push(sampled(SCENE_COLOR, sources.scene_color, samplers.linear_clamp));
		list.push(sampled(SCENE_DEPTH, sources.scene_depth, samplers.nearest_clamp));
		list.push(storage(CAUSTICS_STORE, sources.caustics));
		list.push(sampled(CAUSTICS, sources.caustics, samplers.linear_clamp));
		list.push(sampled(POST_A_SAMPLED, sources.post_a, samplers.linear_clamp));
		list.push(sampled(POST_B_SAMPLED, sources.post_b, samplers.linear_clamp));
		list.push(storage(POST_A_STORE, sources.post_a));
		list.push(storage(POST_B_STORE, sources.post_b));
		// ---- A4 ----
		list.push(storage(GI_RADIANCE_STORE, sources.gi_radiance));
		list.push(sampled(GI_RADIANCE, sources.gi_radiance, samplers.linear_clamp));
		list.push(storage(GI_CACHE_STORE, sources.gi_cache));
		list.push(sampled(GI_CACHE, sources.gi_cache, samplers.linear_clamp));
		list.push(sampled(SCENE_AMBIENT, sources.scene_ambient, samplers.nearest_clamp));
		list.push(storage(SCENE_HDR_STORE, sources.scene_hdr));
		// ---- A5 ----
		list.push(sampled(TAA_HISTORY, sources.taa_history, samplers.linear_clamp));
		list.push(storage(TAA_HISTORY_NEXT_STORE, sources.taa_history_next));
		list.push(sampled(TAA_DEPTH, sources.taa_depth, samplers.nearest_clamp));
		list.push(storage(TAA_OUTPUT_STORE, sources.taa_output));
		// ---- /A5 ----
		let sand = sources.sand;
		let relief = sources.relief;
		list.push(storage(SAND_FINE_CHANGE_STORE, &relief.fine_change));
		list.push(storage(SAND_CELL_CHANGE_STORE, &relief.cell_change));
		list.push(storage(SAND_CELL_SOIL_STORE, &relief.cell_soil));
		list.push(sampled(SAND_RELIEF, &relief.relief, samplers.linear_repeat_mips));
		let mips = std::iter::once(relief.relief.view).chain(relief.relief_mips.iter().copied());
		let infos = mips
			.map(|view| vk::DescriptorImageInfo::default().image_view(view).image_layout(vk::ImageLayout::GENERAL))
			.collect();
		list.push(Resource::Images { binding: SAND_RELIEF_STORE, kind: Kind::STORAGE_IMAGE, infos });
		list.push(buffer(SAND_RELIEF_TILES, Kind::STORAGE_BUFFER, &relief.tiles, vk::WHOLE_SIZE));
		list.push(buffer(SAND_RELIEF_FRESH, Kind::STORAGE_BUFFER, &relief.fresh, vk::WHOLE_SIZE));
		list.push(buffer(SAND_RELIEF_BANK, Kind::STORAGE_BUFFER, &relief.bank, vk::WHOLE_SIZE));
		list.push(buffer(SAND_TRANSIT, Kind::STORAGE_BUFFER, &relief.transit, vk::WHOLE_SIZE));
		list.push(storage(CLUMP_SURFACE_STORE, &sand.clump_surface));
		list.push(sampled(CLUMP_SURFACE, &sand.clump_surface, samplers.linear_clamp));
		list.push(buffer(SAND_PARTICLES, Kind::STORAGE_BUFFER, &sand.particles, vk::WHOLE_SIZE));
		list.push(buffer(SAND_PARTICLE_CONTROL, Kind::STORAGE_BUFFER, &sand.particle_control, vk::WHOLE_SIZE));
		list.push(buffer(SAND_CLUMPS, Kind::STORAGE_BUFFER, &sand.clumps, vk::WHOLE_SIZE));
		// ---- Sand particles (106-109) ----
		let particle_buffers = &sand.particle_buffers;
		list.push(buffer(SAND_PARTICLE_SCRATCH, Kind::STORAGE_BUFFER, &particle_buffers.scratch, vk::WHOLE_SIZE));
		list.push(buffer(SAND_PARTICLE_SHADOW, Kind::STORAGE_BUFFER, &particle_buffers.shadow, vk::WHOLE_SIZE));
		list.push(buffer(SAND_PARTICLE_LAYER, Kind::STORAGE_BUFFER, &particle_buffers.layer, vk::WHOLE_SIZE));
		list.push(buffer(SAND_PARTICLE_LIGHT, Kind::STORAGE_BUFFER, &particle_buffers.light, vk::WHOLE_SIZE));
		// ---- /Sand particles ----
		list.push(buffer(SAND_CLUMP_FIELD, Kind::STORAGE_BUFFER, &sand.clump_field, vk::WHOLE_SIZE));
		// ---- Audio ----
		list.push(buffer(ACOUSTIC_BINS, Kind::STORAGE_BUFFER, sources.acoustic_bins, vk::WHOLE_SIZE));
		// ---- Rocks ----
		let rocks = sources.rocks;
		list.push(buffer(ROCK_FIELD, Kind::STORAGE_BUFFER, &rocks.field, vk::WHOLE_SIZE));
		list.push(buffer(ROCK_GRIDS, Kind::STORAGE_BUFFER, &rocks.grids, vk::WHOLE_SIZE));
		list.push(buffer(ROCK_SURFACE, Kind::STORAGE_BUFFER, &rocks.surface, vk::WHOLE_SIZE));
		list.push(sampled(ROCK_SDF, &rocks.sdf_atlas, samplers.linear_clamp));
		list.push(storage(ROCK_SDF_STORE, &rocks.sdf_atlas));
		list.push(sampled(ROCK_WETNESS, &rocks.wetness, samplers.linear_clamp));
		list.push(storage(ROCK_WETNESS_STORE, &rocks.wetness));
		// ---- Simulation core ----
		list.push(buffer(SIM_PARAMS, Kind::STORAGE_BUFFER, sources.sim_params, vk::WHOLE_SIZE));
		list.push(buffer(SAND_TILES, Kind::STORAGE_BUFFER, sources.sand_tiles, vk::WHOLE_SIZE));
		let sampled_views = sources.sim_images.sampled_views();
		let storage_views = sources.sim_images.storage_views();
		let sampled_bindings = [SIM_RGBA32, SIM_R32, SIM_RG32, SIM_RGBA16];
		let storage_bindings = [SIM_RGBA32_STORE, SIM_R32_STORE, SIM_RG32_STORE, SIM_RGBA16_STORE];
		for (binding, views) in sampled_bindings.into_iter().zip(sampled_views) {
			let infos = views
				.into_iter()
				.map(|view| {
					vk::DescriptorImageInfo::default()
						.image_view(view)
						.sampler(samplers.linear_clamp_mips)
						.image_layout(vk::ImageLayout::GENERAL)
				})
				.collect();
			list.push(Resource::Images { binding, kind: Kind::COMBINED_IMAGE_SAMPLER, infos });
		}
		for (binding, views) in storage_bindings.into_iter().zip(storage_views) {
			let infos = views
				.into_iter()
				.map(|view| vk::DescriptorImageInfo::default().image_view(view).image_layout(vk::ImageLayout::GENERAL))
				.collect();
			list.push(Resource::Images { binding, kind: Kind::STORAGE_IMAGE, infos });
		}
		// ---- Body probes ----
		list.push(buffer(PROBE_QUESTIONS, Kind::STORAGE_BUFFER, sources.probe_questions, vk::WHOLE_SIZE));
		list.push(buffer(PROBE_ANSWERS, Kind::STORAGE_BUFFER, sources.probe_answers, vk::WHOLE_SIZE));
		// ---- Ground cover ----
		let ground = sources.ground;
		list.push(sampled(GROUND_MAP, &ground.ground_map, samplers.linear_clamp));
		list.push(sampled(LITTER_MAP, &ground.litter_map, samplers.linear_clamp));
		list.push(sampled(LITTER_WASH, &ground.wash, samplers.linear_clamp));
		list.push(storage(LITTER_WASH_STORE, &ground.wash));
		list.push(buffer(GROUND_PARAMS, Kind::STORAGE_BUFFER, &ground.params, vk::WHOLE_SIZE));
		list.push(buffer(LITTER_DRAW, Kind::STORAGE_BUFFER, &ground.draw, vk::WHOLE_SIZE));
		list.push(buffer(LITTER_MESHES, Kind::STORAGE_BUFFER, &ground.meshes, vk::WHOLE_SIZE));
		list.push(sampled(FLOOR_ALBEDO, &ground.floor.albedo, ground.floor.sampler));
		list.push(sampled(FLOOR_NORMAL, &ground.floor.normal, ground.floor.sampler));
		list.push(sampled(FLOOR_SURFACE, &ground.floor.surface, ground.floor.sampler));
		let soil_sampled = ground
			.soil
			.iter()
			.map(|image| {
				vk::DescriptorImageInfo::default()
					.image_view(image.sampled_view)
					.sampler(samplers.linear_clamp)
					.image_layout(vk::ImageLayout::GENERAL)
			})
			.collect();
		list.push(Resource::Images { binding: SOIL, kind: Kind::COMBINED_IMAGE_SAMPLER, infos: soil_sampled });
		let soil_storage = ground
			.soil
			.iter()
			.map(|image| vk::DescriptorImageInfo::default().image_view(image.view).image_layout(vk::ImageLayout::GENERAL))
			.collect();
		list.push(Resource::Images { binding: SOIL_STORE, kind: Kind::STORAGE_IMAGE, infos: soil_storage });
		// ---- Vegetation ----
		let flora = sources.flora;
		for (binding, source) in [
			(FLORA_VERTICES, &flora.vertices),
			(FLORA_INSTANCES, &flora.instances),
			(FLORA_MODELS, &flora.models),
			(FLORA_VISIBLE, &flora.visible),
			(FLORA_FRAME, &flora.frame),
			(FLORA_BEND, &flora.bend),
			(FLORA_GROUND, &flora.ground),
			(FLORA_BROKEN, &flora.broken),
		] {
			list.push(buffer(binding, Kind::STORAGE_BUFFER, source, vk::WHOLE_SIZE));
		}
		list.push(sampled(SUN_SHADOW, &flora.shadow.image, flora.shadow_sampler));
		list.push(sampled(FLORA_CANOPY, &flora.canopy, samplers.linear_clamp));
		list.push(sampled(BARK_ALBEDO, &flora.bark.albedo, flora.bark.sampler));
		list.push(sampled(BARK_NORMAL, &flora.bark.normal, flora.bark.sampler));
		list.push(sampled(BARK_SURFACE, &flora.bark.surface, flora.bark.sampler));
		list
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe {
			context.device.destroy_descriptor_pool(self.pool, None);
			context.device.destroy_pipeline_layout(self.pipeline_layout, None);
			context.device.destroy_descriptor_set_layout(self.layout, None);
			context.device.destroy_sampler(self.samplers.linear_clamp, None);
			context.device.destroy_sampler(self.samplers.linear_repeat, None);
			context.device.destroy_sampler(self.samplers.nearest_clamp, None);
			context.device.destroy_sampler(self.samplers.linear_clamp_mips, None);
			context.device.destroy_sampler(self.samplers.linear_repeat_mips, None);
			context.device.destroy_sampler(self.samplers.ocean, None);
		}
	}
}

/// How many descriptors of one kind the set layout holds, so the pool is sized from the layout
/// itself and never falls behind a newly added binding.
fn descriptors_of(bindings: &[vk::DescriptorSetLayoutBinding], kind: vk::DescriptorType) -> u32 {
	bindings
		.iter()
		.filter(|binding| binding.descriptor_type == kind)
		.map(|binding| binding.descriptor_count)
		.sum()
}
