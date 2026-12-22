use std::path::PathBuf;

use stardust_xr_protocol::{
	server::{Server, ServerInterfaceHandler},
	spatial::CreatedSpatial,
};

use crate::{
	core::client::{ConnectedClient, state},
	exposed_interface,
};

exposed_interface!(ServerInterface, "stardust-server");
impl ServerInterfaceHandler for ServerInterface {
	async fn connect(
		&self,
		_ctx: gluon_ipc::Context,
		client: stardust_xr_protocol::client::Client,
		startup_token: Option<String>,
		resource_prefixes: Vec<String>,
	) -> (Server, CreatedSpatial) {
		let (server, state) = ConnectedClient::from_connection(
			client,
			startup_token,
			resource_prefixes.into_iter().map(PathBuf::from).collect(),
		)
		.unwrap();

		(server, state)
	}

	async fn startup_spatial(
		&self,
		_ctx: gluon_ipc::Context,
		startup_token: String,
	) -> Option<CreatedSpatial> {
		Some(state(&startup_token)?.apply())
	}
}
