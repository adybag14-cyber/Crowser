(() => {
    const board = document.createElement("main");
    document.body.appendChild(board);
    const items = new Map(), keys = [];
    function Card(code,points) {
        this.code = code;
        this.points = points;
        this.units = 1;
        this.active = false;
        this.children = null;
        this.first = null;
        this.last = null;
    }
    const styles = document.createElement("style");
    styles.textContent = "main{display:flex;flex-wrap:wrap; gap:3px}article{width:124px;padding:3px;border:1px solid} .selected{color:blue;margin-bottom:4px}";
    document.head.appendChild(styles);
    let sum = 0;
    for (let i = 1; i <= 173; ++i) {
        const id = i*i+11;
        keys.push(id);
        const element = document.createElement("article");
        element.innerHTML = "<b></b><span></span><button></button>";
        element.lastChild.textContent = "+";
        element.dataset.code = id;
        const record = new Card(id,i%13);
        record.first = element.firstChild;
        record.last = element.lastChild;
        items.set(id,record);
        board.appendChild(element);
    }
    board.addEventListener("click", e => {
        const item = items.get(Number(e.target.parentNode.dataset.code));
        item.units++;
        sum++;
    });
    const scale = x => (Math.imul(x,5)+21) % 97;
    const projected = (item,step=1) => ({
        code:item.code,
        label:"Product "+item.code,
        count:item.units,
        amount:scale(item.points)*step*item.units,
        featured:(item.code+step)%11===1
    });
    const summary = entries => entries.reduce((v,r) => v+r.amount,0);
    function draw(step) {
        const journal = [];
        for (const id of keys) {
            const entry = items.get(id);
            if ((entry.code % 7) === (step % 7)) entry.last.click();
            const view = projected(entry,step);
            entry.first.textContent = view.label;
            entry.first.nextSibling.textContent = view.count+" × "+view.amount;
            entry.first.parentNode.className = view.featured?"selected":"";
            journal.push(view);
        }
        return summary(journal);
    }
    const checkpoints = [];
    for(let cycle = 1; cycle <= 13; cycle++) {
        const total = draw(cycle);
        if(cycle % 4 === 0) checkpoints.push([total,board.querySelectorAll(".selected").length,board.offsetHeight>0]);
    }
    return [board.childElementCount,sum,checkpoints];
})()
