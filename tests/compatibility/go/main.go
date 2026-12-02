// Generate independent reference results using the unmodified Go reader.
package main

import (
	"encoding/json"
	"fmt"
	"os"

	ipdb "github.com/ipipdotnet/ipdb-go"
)

type query struct {
	IP     string   `json:"ip"`
	Values []string `json:"values,omitempty"`
	Error  string   `json:"error,omitempty"`
}

func main() {
	if len(os.Args) != 3 {
		panic("usage: go run . <database.ipdb> <output.json>")
	}
	db, err := ipdb.NewCity(os.Args[1])
	if err != nil {
		panic(err)
	}
	ips := []string{
		"1.1.1.1", "27.190.250.164", "118.28.1.1", "118.28.8.8",
		"127.0.0.1", "0.0.0.0", "255.255.255.255", "8.8.8.8",
		"::ffff:1.1.1.1", "::", "2001:250:200::", "not-an-ip",
	}
	var seed uint32 = 42
	for i := 0; i < 2048; i++ {
		seed = seed*1664525 + 1013904223
		ips = append(ips, fmt.Sprintf("%d.%d.%d.%d",
			byte(seed>>24), byte(seed>>16), byte(seed>>8), byte(seed)))
	}
	results := make([]query, 0, len(ips))
	for _, ip := range ips {
		values, err := db.Find(ip, "CN")
		q := query{IP: ip, Values: values}
		if err != nil {
			q.Error = err.Error()
		}
		results = append(results, q)
	}
	output := struct {
		Build   int64    `json:"build"`
		IPv4    bool     `json:"ipv4"`
		IPv6    bool     `json:"ipv6"`
		Fields  []string `json:"fields"`
		Queries []query  `json:"queries"`
	}{db.BuildTime().Unix(), db.IsIPv4(), db.IsIPv6(), db.Fields(), results}
	bytes, err := json.MarshalIndent(output, "", "  ")
	if err != nil {
		panic(err)
	}
	if err := os.WriteFile(os.Args[2], append(bytes, '\n'), 0644); err != nil {
		panic(err)
	}
	fmt.Printf("wrote %d Go reference queries\n", len(results))
}
