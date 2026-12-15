// read only: what the database is, as one word per table (COPY r6 sum.php); the same words later mean the same database. A check that it is the site planned on, not a defence (DESIGN r2 §3).
c_db( true ); $o = array(); foreach ( c_tables() as $t ) { if ( ! preg_match( "~^[A-Za-z0-9_]{1,64}$~D", $t ) ) { c_stop( "table_name_unread" ); } $s = mysqli_fetch_row( c_q( "SHOW CREATE TABLE `$t`" ) )[1]; $h = hash_init( "sha256" ); hash_update( $h, preg_replace( "~ AUTO_INCREMENT=\d+~", "", $s ) );
  $n = 0; $l = array(); $r = mysqli_query( $GLOBALS["c_db"], "SELECT * FROM `$t`", MYSQLI_USE_RESULT ); if ( ! $r ) { c_stop( "table_unread" ); } while ( $x = mysqli_fetch_row( $r ) ) { $l[] = hash( "sha256", serialize( $x ), true ); $n++; } if ( mysqli_errno( $GLOBALS["c_db"] ) ) { c_stop( "table_not_read_whole" ); } mysqli_free_result( $r );
  sort( $l ); hash_update( $h, implode( "", $l ) ); $o[ $t ] = array( "n" => $n, "sha256" => hash_final( $h ) ); }
c_out( array( "sum" => (object) $o ) );
