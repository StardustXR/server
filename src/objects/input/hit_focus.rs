use super::spatial_query_interface;
use gluon_ipc::{Context, Handler, Interface, Node, NodeError, RefExt};
use stardust_xr_protocol::{
	field::{FieldRef as FieldRefProxy, FieldSample, RayMarchResult},
	query::{InterfaceDependency, QueriedInterface, QueryableId},
	spatial::SpatialRef as SpatialRefProxy,
	spatial_query::{
		BeamQuery, BeamQueryHandle, BeamQueryHandler, BeamQueryHandlerHandler, Point, PointsQuery,
		PointsQueryHandle, PointsQueryHandler, PointsQueryHandlerHandler,
	},
	types::Vec3F,
};
use std::{
	collections::HashMap,
	sync::{Arc, Mutex, OnceLock},
};
use tracing::error;

pub trait Focusable: Interface + RefExt + Clone + Send + Sync + 'static {}
impl<T: Interface + RefExt + Clone + Send + Sync + 'static> Focusable for T {}

/// whatever with interface `I` is closest to some points that follow what an input
/// method is aimed at, like keyboard focus following the mouse
pub struct HitFocus<I: Focusable> {
	matched: Node<Near<I>>,
	handle: Arc<OnceLock<PointsQueryHandle>>,
}
impl<I: Focusable> HitFocus<I> {
	pub fn new(reference_spatial: SpatialRefProxy) -> Result<Self, NodeError> {
		let (matched, handler) = PointsQueryHandler::new_node(Near(Matched::<I>(Mutex::default())))?;
		let handle = Arc::new(OnceLock::new());
		tokio::spawn({
			let handle = handle.clone();
			async move {
				let result = spatial_query_interface()
					.points_query(PointsQuery {
						handler: handler.into_proxy(),
						interfaces: vec![InterfaceDependency {
							id: I::ID.into(),
							optional: false,
						}],
						reference_spatial,
						points: vec![],
					})
					.await;
				match result {
					Ok(Ok(created)) => {
						let _ = handle.set(created);
					}
					Ok(Err(err)) => error!("failed to create {} focus query: {err}", I::ID),
					Err(err) => error!("failed to create {} focus query: {err}", I::ID),
				}
			}
		});
		Ok(HitFocus { matched, handle })
	}

	pub fn update(&self, points: Vec<Point>) {
		if let Some(handle) = self.handle.get() {
			let _ = handle.update(points);
		}
	}

	pub fn closest(&self) -> Option<I> {
		self.matched.0.closest()
	}
}

/// the first thing with interface `I` along a beam, whether or not it takes input
pub struct BeamFocus<I: Focusable> {
	matched: Node<Aimed<I>>,
	_handle: Arc<OnceLock<BeamQueryHandle>>,
}
impl<I: Focusable> BeamFocus<I> {
	/// the beam points down -Z of `reference_spatial` and follows it
	pub fn new(reference_spatial: SpatialRefProxy, margin: f32) -> Result<Self, NodeError> {
		let (matched, handler) = BeamQueryHandler::new_node(Aimed(Matched::<I>(Mutex::default())))?;
		let handle = Arc::new(OnceLock::new());
		tokio::spawn({
			let handle = handle.clone();
			async move {
				let result = spatial_query_interface()
					.beam_query(BeamQuery {
						handler: handler.into_proxy(),
						interfaces: vec![InterfaceDependency {
							id: I::ID.into(),
							optional: false,
						}],
						reference_spatial,
						origin: Vec3F::from([0.0, 0.0, 0.0]),
						direction: Vec3F::from([0.0, 0.0, -1.0]),
						max_length: f32::MAX,
						margin,
					})
					.await;
				match result {
					Ok(Ok(created)) => {
						let _ = handle.set(created);
					}
					Ok(Err(err)) => error!("failed to create {} beam focus query: {err}", I::ID),
					Err(err) => error!("failed to create {} beam focus query: {err}", I::ID),
				}
			}
		});
		Ok(BeamFocus {
			matched,
			_handle: handle,
		})
	}

	pub fn closest(&self) -> Option<I> {
		self.matched.0.closest()
	}
}

#[derive(Debug)]
struct Matched<I: Focusable>(Mutex<HashMap<QueryableId, (I, f32)>>);
impl<I: Focusable> Matched<I> {
	fn enter(&self, obj: QueryableId, interfaces: Vec<QueriedInterface>, distance: f32) {
		let Some(interface) = interfaces.into_iter().find(|i| i.interface_id == I::ID) else {
			return;
		};
		self.0
			.lock()
			.unwrap()
			.insert(obj, (I::from_ref(interface.interface), distance));
	}
	fn moved(&self, obj: QueryableId, distance: f32) {
		if let Some(entry) = self.0.lock().unwrap().get_mut(&obj) {
			entry.1 = distance;
		}
	}
	fn closest(&self) -> Option<I> {
		self.0
			.lock()
			.unwrap()
			.values()
			.min_by(|(_, a), (_, b)| a.total_cmp(b))
			.map(|(i, _)| i.clone())
	}
}
#[derive(Debug, Handler)]
struct Near<I: Focusable>(Matched<I>);
impl<I: Focusable> PointsQueryHandlerHandler for Near<I> {
	async fn entered(
		&self,
		_ctx: Context,
		obj: QueryableId,
		_field: FieldRefProxy,
		_spatial: SpatialRefProxy,
		interfaces: Vec<QueriedInterface>,
		sample: FieldSample,
	) {
		self.0.enter(obj, interfaces, sample.distance);
	}
	async fn interfaces_changed(
		&self,
		_ctx: Context,
		_obj: QueryableId,
		_interfaces: Vec<QueriedInterface>,
	) {
	}
	async fn moved(&self, _ctx: Context, obj: QueryableId, sample: FieldSample) {
		self.0.moved(obj, sample.distance);
	}
	async fn left(&self, _ctx: Context, obj: QueryableId) {
		self.0.0.lock().unwrap().remove(&obj);
	}
}
#[derive(Debug, Handler)]
struct Aimed<I: Focusable>(Matched<I>);
impl<I: Focusable> BeamQueryHandlerHandler for Aimed<I> {
	async fn intersected(
		&self,
		_ctx: Context,
		obj: QueryableId,
		_field: FieldRefProxy,
		_spatial: SpatialRefProxy,
		interfaces: Vec<QueriedInterface>,
		march_result: RayMarchResult,
	) {
		self.0.enter(obj, interfaces, march_result.deepest_point_distance);
	}
	async fn interfaces_changed(
		&self,
		_ctx: Context,
		_obj: QueryableId,
		_interfaces: Vec<QueriedInterface>,
	) {
	}
	async fn moved(&self, _ctx: Context, obj: QueryableId, march_result: RayMarchResult) {
		self.0.moved(obj, march_result.deepest_point_distance);
	}
	async fn left(&self, _ctx: Context, obj: QueryableId) {
		self.0.0.lock().unwrap().remove(&obj);
	}
}
