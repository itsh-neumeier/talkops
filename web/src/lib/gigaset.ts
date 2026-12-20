export type Values = Record<string, string | null>;
export interface Parameter {
	scope: string;
	name: string;
	group: string;
	kind: string;
	secret: boolean;
	options: string[];
	min: number | null;
	max: number | null;
	max_length: number;
	index_min: number | null;
	index_max: number | null;
	min_base: string;
	models: string[];
	source: string;
	tested: boolean;
}
export interface Handset {
	model: string;
	firmware: string;
	values: Values;
	account: Values;
	provisioning_window: number;
	suota_window: number;
}
export interface Window {
	slot: number;
	enabled: boolean;
	name: string;
	start: string;
	days: string[];
	force: boolean;
	duration: number;
	asset_id: string | null;
}
export interface Network {
	mode: string;
	address: string;
	netmask: string;
	gateway: string;
	dns: string[];
	vlan: number | null;
	priority: number;
}
export interface SecurityProfile {
	name: string;
	certificate_path: string;
	key_path: string;
	key_password: string;
	services: string[];
}
export interface Policy {
	base_firmware: string;
	base: Values;
	account_defaults: Values;
	handset_defaults: Values;
	models: Record<string, Values>;
	handsets: Record<string, Handset>;
	cells: Record<string, Values>;
	windows: Window[];
	update_windows: Window[];
	network: Network | null;
	ca_certificates: string[];
	client_certificate: { certificate: string; key: string } | null;
	security_profiles: SecurityProfile[];
	maintenance_armed: boolean;
}
export interface PolicyView {
	revision: number;
	policy: Policy;
	defaults: Policy;
	defaults_revision: number;
	downloaded: Record<string, { revision: number; defaults_revision: number; at: string }>;
}
export interface GigasetAsset {
	id: string;
	name: string;
	kind: string;
	model: string;
	version: string;
	size: number;
	sha256: string;
}
