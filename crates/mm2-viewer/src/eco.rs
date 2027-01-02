//! An outdoor track's trees and bushes: its `.esb` eco-system placed as
//! `ECO.RES` models, with the trunks solid (Tree Collision).

use glam::Vec3;
use mm2_formats::esb::{EcoSystem, Shape};
use mm2_formats::rs2;
use mm2_formats::scn::{Lighting, Placement};
use mm2_formats::trn::Terrain;
use mm2_physics::collision::Trunk;

/// Each object as a model placement, and the trunks; and each placement's
/// far billboard, when its species has one. A species not in `models`
/// (`ECO.RES`) may be a model the `track` brings of its own.
pub fn place(eco: &EcoSystem, models: &rs2::Archive, track: &rs2::Archive, terrain: &Terrain) -> (Vec<Placement>, Vec<Trunk>, Vec<Option<crate::objects::Billboard>>) {
    // Positions count in the world's larger side over 65536 (0x45a290):
    // the collision grid's extent (0x4e39f5), which is the terrain's span,
    // one sample short of its size.
    let unit = (terrain.size - 1) as f32 * terrain.scale / 65536.0;
    // Each species' model, for its height and spread.
    let sizes: Vec<Option<(f32, f32)>> = eco
        .species
        .iter()
        .map(|s| {
            // Without the original's plants, the free pack's stand-in.
            let file = format!("{}.slt", s.name);
            let Some(data) = models.get(&file).or_else(|| track.get(&file)) else {
                return crate::freepack::plant_size(&s.name);
            };
            let model = mm2_formats::slt::parse(data).ok()?;
            let (mut top, mut spread) = (0.0f32, 0.0f32);
            for p in model.lods.first()?.surfaces.iter().flat_map(|s| &s.positions) {
                top = top.max(p[1]);
                spread = spread.max(p[0].abs()).max(p[2].abs());
            }
            (top > 0.0 && spread > 0.0).then_some((top, spread))
        })
        .collect();
    let mut placements = Vec::with_capacity(eco.objects.len());
    let mut billboards = Vec::with_capacity(eco.objects.len());
    let mut trunks = Vec::new();
    for o in &eco.objects {
        let Some(i) = eco.species.iter().position(|s| s.slot == o.species) else {
            continue;
        };
        let species = &eco.species[i];
        let position = Vec3::from(o.position.map(|p| p as f32 * unit));
        let (height, width) = (species.height_of(o.height), species.width_of(o.width));
        if let Some((top, spread)) = sizes[i] {
            // Stretched to its height, spread to its width.
            let (up, out) = (height / top, width / spread);
            placements.push(Placement {
                model: format!("{}.slt", species.name),
                position: position.into(),
                look: [0.0, 0.0, 1.0],
                up: [0.0, 1.0, 0.0],
                scale: [out, up, out],
                lighting: Lighting::Plant,
            });
            // Far off, its picture in the eco-system's LOD3 picture, as the
            // game drew far trees: as tall, as much wider or narrower than
            // the species' own as this one is.
            let r = species.billboard_rect;
            let shape = (width / species.width[0].max(0.01)) / (height / species.height[0].max(0.01));
            // The free pack's plants have no far pictures: drawn whole.
            let pictured = !species.billboard.is_empty() && models.get(&species.billboard).is_some();
            billboards.push((pictured && r[1] > r[0] && r[2] > r[3]).then(|| crate::objects::Billboard {
                texture: species.billboard.to_ascii_lowercase(),
                rect: r,
                height,
                shape,
            }));
        }
        // A trunk is a mesh, only moved to the object (0x457e60): the
        // object's size doesn't scale it.
        for shape in &species.shapes {
            if let Shape::Trunk { radius, height } = *shape {
                trunks.push(Trunk {
                    base: position,
                    radius,
                    height,
                });
            }
        }
    }
    (placements, trunks, billboards)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm2_formats::esb::{Object, Species};

    /// A plant `ECO.RES` lacks is placed when the track brings its model.
    #[test]
    fn a_track_may_bring_a_plant_of_its_own() {
        let model = b"[Materials]\r\nNumberOfMaterials=1\r\n[Material - 0]\r\nTextureMap=a.tga\r\n[Object Hierarchy]\r\nfir,NONE,1,0,0,0,1,0,0,0,1,0,0,0\r\n[LOD Information]\r\nNumberOfLOD=1\r\n[LOD 0]\r\nNumberOfSurfaces=1\r\n[LOD 0 - Surface 0]\r\nNumberOfVertices=3\r\nNumberOfFaces=1\r\nNumberOfMaterials=1\r\nMaterial#0=0\r\n[LOD 0 - Surface 0 - Vertices]\r\n-2,0,0,0,0,1,0,1,.5,0,1,0,1,1,1\r\n2,0,0,0,0,1,1,1,.5,0,1,0,1,1,1\r\n0,10,0,0,0,1,1,0,.5,0,1,0,1,1,1\r\n[LOD 0 - Surface 0 - Faces]\r\n0,1,2\r\n[LOD 0 - Surface 0 - Object Pointer List]\r\n0,3\r\n";
        let species = Species {
            slot: 1,
            name: "trackfir".into(),
            billboard: String::new(),
            height: [40.0; 3],
            width: [8.0; 3],
            billboard_rect: [0.0; 5],
            billboard_extra: [0.0; 2],
            shapes: vec![],
        };
        let eco = EcoSystem { species: vec![species], objects: vec![Object { species: 1, position: [0; 3], height: 0, width: 0 }] };
        let ground = Terrain {
            kind: 1,
            size: 3,
            heights: vec![0.0; 9],
            normals: vec![[0, 127, 0]; 9],
            surfaces: vec![0; 9],
            scale: 4.0,
            textures: Vec::new(),
            tiles: Vec::new(),
        };
        let (none, with) = (rs2::build(&[("a.txt", b"a")]), rs2::build(&[("trackfir.slt", model)]));
        let (none, with) = (rs2::Archive::parse(&none).unwrap(), rs2::Archive::parse(&with).unwrap());
        assert!(place(&eco, &none, &none, &ground).0.is_empty());
        let placed = place(&eco, &none, &with, &ground).0;
        assert_eq!(placed[0].scale, [4.0, 4.0, 4.0]);
    }
}
