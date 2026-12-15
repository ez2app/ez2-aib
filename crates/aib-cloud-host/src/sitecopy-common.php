// ez2 site copy, shared by every part (aib-cloud-host site copy-main; DESIGN-ez2pm-site-copy-rust r2 §5, COPY r6 common.php). Run by `wp eval --skip-wordpress` as the site's own account: WordPress, its plugins, its must-load plugins and its theme are never loaded, but c_db runs the site's wp-config.php (WP-CLI's get_wp_config_code: the file as written, less its wp-settings.php line) for the database login, and that file may require others: every word out is the site's and untrusted (afb95 s2 C5). PHP opens values and judges nothing; aib-cloud-host reads every word of it strictly.
error_reporting( 0 ); mysqli_report( MYSQLI_REPORT_OFF ); ini_set( "memory_limit", "512M" );
// one of this program's own words, never a value or a name read from the site; it ends with 0 on purpose: aib-cloud-host reads the word, and a run that did not end with 0 is one that could not be read
function c_stop( $why ) { fwrite( STDOUT, "STOP " . preg_replace( "~[^a-z_]~", "_", $why ) . "\n" ); exit( 0 ); }
function c_out( $a ) { $j = json_encode( $a ); if ( false === $j ) { c_stop( "encode" ); } fwrite( STDOUT, $j . "\n" ); }
function c_db( $read_only ) {
  eval( WP_CLI::get_runner()->get_wp_config_code() ); $h = explode( ":", DB_HOST, 2 ); $sock = isset( $h[1] ) && "/" === $h[1][0] ? $h[1] : null; $db = mysqli_init();
  if ( ! mysqli_real_connect( $db, $h[0], DB_USER, DB_PASSWORD, DB_NAME, $sock || ! isset( $h[1] ) ? 0 : (int) $h[1], $sock ) || ! mysqli_set_charset( $db, "utf8mb4" ) ) { c_stop( "no_database" ); }
  if ( $read_only && ( ! mysqli_query( $db, "SET SESSION TRANSACTION READ ONLY" ) || ! mysqli_query( $db, "START TRANSACTION WITH CONSISTENT SNAPSHOT, READ ONLY" ) ) ) { c_stop( "no_read_only" ); }
  if ( ! preg_match( "~^[A-Za-z0-9_]{1,40}$~D", $table_prefix ) || ( defined( "MULTISITE" ) && MULTISITE ) ) { c_stop( "not_single_site" ); }
  $GLOBALS["c_db"] = $db; $GLOBALS["c_p"] = $table_prefix; }
function c_q( $s ) { $r = mysqli_query( $GLOBALS["c_db"], $s ); if ( false === $r ) { c_stop( "query_failed" ); } return $r; }
function c_rows( $s ) { return mysqli_fetch_all( c_q( $s ), MYSQLI_ASSOC ); }
function c_s( $v ) { return null === $v ? "NULL" : "'" . mysqli_real_escape_string( $GLOBALS["c_db"], $v ) . "'"; }
function c_in( $a ) { return "(" . implode( ",", array_map( "c_s", $a ? $a : array( "\x01none" ) ) ) . ")"; }
function c_ids( $a ) { return "(" . implode( ",", array_map( "intval", $a ? $a : array( -1 ) ) ) . ")"; }
function c_tables() { return array_column( c_rows( "SELECT table_name AS n FROM information_schema.tables WHERE table_schema = DATABASE() ORDER BY 1" ), "n" ); }
function c_looks_stored( $v ) { return is_string( $v ) && preg_match( "~^\s*([abdisOCE]:|N;)~", $v ); }
// a whole pack of settings where one value is wanted: a stored array or object, or the same as JSON
function c_pack( $v ) { return is_string( $v ) && ( preg_match( "~^\s*([aOC]:\d|s:\d+:\")~", $v ) || ( preg_match( "~^\s*[\[{\"]~", $v ) && ( is_array( $j = json_decode( $v, true ) ) ? array() !== $j : is_string( $j ) && c_pack( $j ) ) ) ); }
// a stored value opened: arrays and plain values only. An object, or a text that says it is stored and cannot be opened, is not for us.
function c_open( $v, &$ok ) { $u = @unserialize( trim( $v ), array( "allowed_classes" => false ) ); $ok = false !== $u || "b:0;" === trim( $v ); if ( $ok ) { $a = array( $u ); array_walk_recursive( $a, function ( $x ) use ( &$ok ) { if ( is_object( $x ) ) { $ok = false; } } ); } return $u; }
// a value as a tree for aib-cloud's sitecopy::tree: every text in base64; a text PHP opened (a stored or JSON value inside it, at any depth) is {"o": …}, even when it opened to a plain text (afb95 sitecopy 1a L1, 1c); an object is its array
function t_node( $v, $d ) { if ( $d > 64 ) { c_stop( "too_deep" ); } if ( is_object( $v ) ) { $v = (array) $v; }
  if ( is_string( $v ) ) { $o = t_open( $v, $d ); return null === $o ? array( "s" => base64_encode( $v ) ) : array( "o" => $o ); }
  if ( is_array( $v ) ) { $a = array(); foreach ( $v as $k => $w ) { $a[] = array( is_int( $k ) ? array( "i" => $k ) : array( "k" => base64_encode( (string) $k ) ), t_node( $w, $d + 1 ) ); } return array( "a" => $a ); }
  return array( "x" => null ); }
// COPY r7 keys.php k_walk, rule for rule: a text that looks stored is opened when it can be (what does not open stays a text); else one whose first sign is { or [ (nothing before it) is opened when it is JSON of an array. null: not opened.
function t_open( $v, $d ) { if ( c_looks_stored( $v ) ) { $u = @unserialize( trim( $v ), array( "allowed_classes" => false ) ); return false === $u ? null : t_node( $u, $d + 1 ); }
  if ( "" !== $v && ( "{" === $v[0] || "[" === $v[0] ) && is_array( $j = json_decode( $v, true ) ) ) { return t_node( $j, $d + 1 ); } return null; }
