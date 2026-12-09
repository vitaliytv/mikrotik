# Keep monitor-only Netwatch probes pinned to the current DHCP address of the LMT WAN.
:if ([/system script job print count-only as-value where script=[:jobname]] > 1) do={ :error "WAN-quality-sync is already running" }

:local clientName "client2"
:local tableName "to_WAN1"
:local clientId [/ip dhcp-client find where name=$clientName]
:if ([:len $clientId] != 1) do={ :error ("WANQUALITY sync missing DHCP client=" . $clientName) }
:local addressWithMask [/ip dhcp-client get $clientId address]
:local slash [:find $addressWithMask "/"]
:if ([:typeof $slash] = "nil") do={ :error "WANQUALITY sync missing address wan=lmt" }
:local address [:pick $addressWithMask 0 $slash]

:local ruleIds [/routing rule find where comment="WANQUALITY route lmt"]
:if ([:len $ruleIds] != 1) do={ :error "WANQUALITY sync expected one route rule wan=lmt" }
/routing rule set $ruleIds src-address=($address . "/32") action=lookup-only-in-table table=$tableName

:local probeIds [/tool netwatch find where comment="WANQUALITY probe lmt"]
:if ([:len $probeIds] != 5) do={ :error "WANQUALITY sync expected five probes wan=lmt" }
/tool netwatch set $probeIds src-address=$address
