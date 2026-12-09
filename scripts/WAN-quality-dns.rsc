# Keep DNS quality measurements aligned with the RouterOS cache and the LMT path.
:local lmtAddressWithMask [/ip dhcp-client get [find where name="client2"] address]
:local lmtAddress [:pick $lmtAddressWithMask 0 [:find $lmtAddressWithMask "/"]]

/tool netwatch set [find where name="WAN-quality-lmt-dns"] comment="WANQUALITY probe lmt" type=dns host=cloudflare.com record-type=A dns-server=192.168.0.1 src-address=$lmtAddress interval=15m timeout=5s start-delay=4s startup-delay=5m disabled=no test-script={
  :local answer $ip
  :if ([:typeof $answer] = "nil") do={ :set answer none }
  :log info ("WANQUALITY type=dns wan=lmt target=cloudflare.com server=192.168.0.1 status=" . $status . " answer=" . $answer)
}

:if ([:len [/tool netwatch find where name="WAN-quality-lmt-dns-secondary"]] = 0) do={
  /tool netwatch add name="WAN-quality-lmt-dns-secondary" comment="WANQUALITY probe lmt" type=dns host=cloudflare.com record-type=A dns-server=8.8.8.8 src-address=$lmtAddress interval=15m timeout=5s start-delay=44s startup-delay=5m test-script={
    :local answer $ip
    :if ([:typeof $answer] = "nil") do={ :set answer none }
    :log info ("WANQUALITY type=dns wan=lmt target=cloudflare.com server=8.8.8.8 status=" . $status . " answer=" . $answer)
  }
} else={
  /tool netwatch set [find where name="WAN-quality-lmt-dns-secondary"] comment="WANQUALITY probe lmt" type=dns host=cloudflare.com record-type=A dns-server=8.8.8.8 src-address=$lmtAddress interval=15m timeout=5s start-delay=44s startup-delay=5m disabled=no test-script={
    :local answer $ip
    :if ([:typeof $answer] = "nil") do={ :set answer none }
    :log info ("WANQUALITY type=dns wan=lmt target=cloudflare.com server=8.8.8.8 status=" . $status . " answer=" . $answer)
  }
}
