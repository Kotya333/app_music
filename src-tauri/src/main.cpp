#include <bits/stdc++.h>
using namespace std;
using ll = long long;

const ll INF = 500;
const ll LG = 34;
const ll maxn = 1e5 + 100;

vector<vector<ll>> up(LG, vector<ll>(maxn));
vector<ll> used(maxn);
vector<ll> s(maxn);

signed main() {
    ll n;
    cin >> n;
    vector<ll> a(n);
    for (ll i = 0; i < n; ++i) {
        cin >> a[i];
    }
    ll q;
    cin >> q;
    for (ll i = 0; i < q; ++i) {
        ll x, y;
        cin >> x >> y;
        
    }
}